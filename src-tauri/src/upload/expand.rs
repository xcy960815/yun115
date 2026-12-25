use std::collections::HashMap;
use std::path::PathBuf;

use serde::Serialize;

use crate::error::CoreError;
use crate::json::is_numeric_id;

use super::MAX_UPLOAD_BATCH;

/// 展开本地目录时额外扫描上限，避免在超大目录树上卡住。
const MAX_UPLOAD_EXPAND_DIRS: usize = 500;
const MAX_UPLOAD_EXPAND_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpandedFile {
    /// 本地绝对路径。
    pub path: String,
    /// 相对拖放根的展示路径；直接拖入的文件为空（展示用文件名）。
    pub relative_path: String,
    /// 该文件应落在的相对目录（空串表示目标根目录本身）。
    pub relative_dir: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpandLocalPathsResult {
    pub files: Vec<ExpandedFile>,
    /// 需要在云端创建的相对目录（已按深度排序，父目录在前）。
    pub folders: Vec<String>,
    pub truncated: bool,
    pub scanned_dirs: u32,
    pub skipped: u32,
}

/// 将拖放路径展开为结构化上传计划：文件带相对目录、目录按深度排序。
/// 跳过符号链接与隐藏文件（`.` 开头，对齐 115-Desktop FolderUploadPlanner）；
/// 单次最多 [`MAX_UPLOAD_BATCH`] 个文件，超出 `truncated=true`。
/// 目录根以自身名称作前缀，使云端保留顶层文件夹；多个目录根也因此不会撞名。
pub fn expand_local_paths(raw_paths: Vec<String>) -> Result<ExpandLocalPathsResult, CoreError> {
    if raw_paths.is_empty() {
        return Err(CoreError::INVALID_QUERY);
    }
    let roots: Vec<(PathBuf, String)> = raw_paths
        .iter()
        .filter_map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.contains('\0') {
                return None;
            }
            let path = PathBuf::from(trimmed);
            let display_root = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            Some((path, display_root))
        })
        .collect();
    if roots.is_empty() {
        return Ok(ExpandLocalPathsResult {
            files: Vec::new(),
            folders: Vec::new(),
            truncated: false,
            scanned_dirs: 0,
            skipped: raw_paths.len() as u32,
        });
    }
    let mut files = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    let mut seen_folders = std::collections::HashSet::new();
    let mut truncated = false;
    let mut scanned_dirs = 0u32;
    let mut skipped = 0u32;

    for (root, display_root) in &roots {
        // 目录根保留自身名称；单文件直接落在目标目录。
        let prefix = if root.is_dir() {
            display_root.clone()
        } else {
            String::new()
        };
        // 栈条目为 (路径, 自身完整相对路径, 深度)；根的相对路径即 prefix（可空）。
        let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.clone(), prefix.clone(), 0)];
        while let Some((path, own_relative, depth)) = stack.pop() {
            if files.len() >= MAX_UPLOAD_BATCH {
                truncated = true;
                stack.clear();
                break;
            }
            let meta = match std::fs::symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            if meta.file_type().is_symlink() {
                skipped += 1;
                continue;
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            if depth > 0 && name.starts_with('.') {
                skipped += 1;
                continue;
            }
            if meta.is_file() {
                // 文件自身相对路径去掉末段即所在目录。
                let relative_dir = match own_relative.rsplit_once('/') {
                    Some((parent, _)) => parent.to_owned(),
                    None => String::new(),
                };
                files.push(ExpandedFile {
                    path: path.to_string_lossy().into_owned(),
                    relative_path: if own_relative.is_empty() {
                        name
                    } else {
                        own_relative
                    },
                    relative_dir,
                });
                continue;
            }
            if !meta.is_dir() {
                skipped += 1;
                continue;
            }
            if depth >= MAX_UPLOAD_EXPAND_DEPTH {
                truncated = true;
                skipped += 1;
                continue;
            }
            if scanned_dirs as usize >= MAX_UPLOAD_EXPAND_DIRS {
                truncated = true;
                stack.clear();
                break;
            }
            scanned_dirs += 1;
            if !own_relative.is_empty() && seen_folders.insert(own_relative.clone()) {
                folders.push(own_relative.clone());
            }
            let entries = match std::fs::read_dir(&path) {
                Ok(entries) => entries,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            let mut children = Vec::new();
            for entry in entries {
                let Ok(entry) = entry else {
                    skipped += 1;
                    continue;
                };
                let child_name = entry.file_name().to_string_lossy().into_owned();
                let child_relative = if own_relative.is_empty() {
                    child_name
                } else {
                    format!("{own_relative}/{child_name}")
                };
                children.push((entry.path(), child_relative));
            }
            // 稳定一点的展开顺序，便于测试与排错。
            children.sort();
            for (child_path, child_relative) in children.into_iter().rev() {
                stack.push((child_path, child_relative, depth + 1));
            }
        }
    }

    // 父目录在前，保证云端创建顺序。
    folders.sort();

    Ok(ExpandLocalPathsResult {
        files,
        folders,
        truncated,
        scanned_dirs,
        skipped,
    })
}

/// 解析（必要时创建）相对目录链，返回云端目录 ID。
/// `resolved` 缓存批内映射；`relative_dir` 为空直接返回目标根。
pub(super) async fn ensure_relative_dir(
    http: &crate::http::HttpClient,
    access_token: &str,
    root_folder_id: &str,
    relative_dir: &str,
    resolved: &mut HashMap<String, String>,
) -> Result<String, CoreError> {
    if let Some(cached) = resolved.get(relative_dir) {
        return Ok(cached.clone());
    }
    let components = split_relative_dir(relative_dir)?;
    let mut current = root_folder_id.to_owned();
    let mut walked = String::new();
    for component in components {
        walked = if walked.is_empty() {
            component.to_owned()
        } else {
            format!("{walked}/{component}")
        };
        if let Some(cached) = resolved.get(&walked) {
            current = cached.clone();
            continue;
        }
        current = ensure_subfolder(http, access_token, &current, component).await?;
        resolved.insert(walked.clone(), current.clone());
    }
    resolved.insert(relative_dir.to_owned(), current.clone());
    Ok(current)
}

/// 拆分并校验相对目录：拒绝空段、`.`/`..`、反斜杠与超长路径。
fn split_relative_dir(relative_dir: &str) -> Result<Vec<&str>, CoreError> {
    if relative_dir.is_empty() {
        return Ok(Vec::new());
    }
    if relative_dir.contains('\\') || relative_dir.contains('\0') || relative_dir.len() > 1024 {
        return Err(CoreError::INVALID_TARGET);
    }
    let components: Vec<&str> = relative_dir.split('/').collect();
    if components.is_empty()
        || components
            .iter()
            .any(|part| part.is_empty() || *part == "." || *part == "..")
    {
        return Err(CoreError::INVALID_TARGET);
    }
    Ok(components)
}

/// 在父目录下找同名子目录；找不到才创建（防重复拖放产生重名目录）。
/// 目录查找按页扫描父目录列表，最多 [`MAX_FOLDER_LOOKUP_PAGES`] 页。
async fn ensure_subfolder(
    http: &crate::http::HttpClient,
    access_token: &str,
    parent_id: &str,
    name: &str,
) -> Result<String, CoreError> {
    let mut offset = 0u64;
    for _ in 0..MAX_FOLDER_LOOKUP_PAGES {
        let query = crate::files::FilesQuery {
            folder_id: parent_id.to_owned(),
            offset,
            limit: 200,
            order: crate::files::FileOrder::FileName,
            ascending: true,
            filter: crate::files::FileFilter::All,
        };
        let page = crate::files::list_files(http, access_token, &query).await?;
        for entry in &page.files {
            if entry.is_directory && entry.name == name {
                return Ok(entry.id.clone());
            }
        }
        if !page.has_more {
            break;
        }
        offset += page.files.len() as u64;
    }
    let created = crate::files::create_folder(http, access_token, parent_id, name).await?;
    Ok(created.id)
}

const MAX_FOLDER_LOOKUP_PAGES: u32 = 3;

pub(super) fn normalize_folder_id(value: &str) -> Result<String, CoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok("0".to_owned());
    }
    if !is_numeric_id(trimmed) {
        return Err(CoreError::INVALID_TARGET);
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn rejects_bad_folder_id() {
        assert_eq!(
            normalize_folder_id("abc").unwrap_err(),
            CoreError::INVALID_TARGET
        );
        assert_eq!(normalize_folder_id("").unwrap(), "0");
    }

    #[test]
    fn expands_nested_dirs_and_caps_batch() {
        let root = std::env::temp_dir().join(format!("yun115-expand-{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("root.txt"), b"1").unwrap();
        std::fs::write(root.join("a/one.txt"), b"2").unwrap();
        std::fs::write(root.join("a/b/two.txt"), b"3").unwrap();
        let result = expand_local_paths(vec![root.to_string_lossy().into_owned()]).unwrap();
        assert_eq!(result.files.len(), 3);
        assert!(!result.truncated);
        assert!(result.scanned_dirs >= 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn expand_builds_relative_dirs_and_skips_hidden() {
        let root = std::env::temp_dir().join(format!("yun115-tree-{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("sub/inner")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(root.join("top.txt"), b"1").unwrap();
        std::fs::write(root.join("sub/one.txt"), b"2").unwrap();
        std::fs::write(root.join("sub/inner/deep.txt"), b"3").unwrap();
        std::fs::write(root.join("sub/.secret"), b"4").unwrap();
        std::fs::write(root.join(".hidden/ignored.txt"), b"5").unwrap();
        let root_name = root.file_name().unwrap().to_str().unwrap();
        let result = expand_local_paths(vec![root.to_string_lossy().into_owned()]).unwrap();
        assert_eq!(result.files.len(), 3);
        assert_eq!(
            result.folders,
            vec![
                root_name.to_owned(),
                format!("{root_name}/sub"),
                format!("{root_name}/sub/inner"),
            ]
        );
        let top = result
            .files
            .iter()
            .find(|file| file.relative_path == format!("{root_name}/top.txt"))
            .unwrap();
        assert_eq!(top.relative_dir, root_name);
        let deep = result
            .files
            .iter()
            .find(|file| file.relative_path == format!("{root_name}/sub/inner/deep.txt"))
            .unwrap();
        assert_eq!(deep.relative_dir, format!("{root_name}/sub/inner"));
        assert!(result.skipped >= 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn expand_prefixes_relative_paths_when_multiple_dir_roots() {
        let left = std::env::temp_dir().join(format!("yun115-L-{}", Uuid::new_v4()));
        let right = std::env::temp_dir().join(format!("yun115-R-{}", Uuid::new_v4()));
        std::fs::create_dir_all(left.join("same")).unwrap();
        std::fs::create_dir_all(right.join("same")).unwrap();
        std::fs::write(left.join("same/a.txt"), b"1").unwrap();
        std::fs::write(right.join("same/b.txt"), b"2").unwrap();
        let left_name = left.file_name().unwrap().to_string_lossy().into_owned();
        let right_name = right.file_name().unwrap().to_string_lossy().into_owned();
        let result = expand_local_paths(vec![
            left.to_string_lossy().into_owned(),
            right.to_string_lossy().into_owned(),
        ])
        .unwrap();
        assert_eq!(result.files.len(), 2);
        assert!(
            result
                .files
                .iter()
                .any(|file| file.relative_path == format!("{left_name}/same/a.txt"))
        );
        assert!(
            result
                .files
                .iter()
                .any(|file| file.relative_path == format!("{right_name}/same/b.txt"))
        );
        let _ = std::fs::remove_dir_all(&left);
        let _ = std::fs::remove_dir_all(&right);
    }

    #[test]
    fn expand_keeps_bare_names_for_flat_files() {
        let dir = std::env::temp_dir().join(format!("yun115-flat-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("plain.txt");
        std::fs::write(&file, b"1").unwrap();
        let result = expand_local_paths(vec![file.to_string_lossy().into_owned()]).unwrap();
        assert_eq!(result.files.len(), 1);
        assert_eq!(result.files[0].relative_path, "plain.txt");
        assert_eq!(result.files[0].relative_dir, "");
        assert!(result.folders.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn split_relative_dir_rejects_traversal() {
        assert!(split_relative_dir("").unwrap().is_empty());
        assert_eq!(split_relative_dir("a/b").unwrap(), vec!["a", "b"]);
        assert_eq!(
            split_relative_dir("a/../b").unwrap_err(),
            CoreError::INVALID_TARGET
        );
        assert_eq!(
            split_relative_dir("a//b").unwrap_err(),
            CoreError::INVALID_TARGET
        );
        assert_eq!(
            split_relative_dir("a\\b").unwrap_err(),
            CoreError::INVALID_TARGET
        );
    }

    #[test]
    fn truncates_when_over_batch() {
        let root = std::env::temp_dir().join(format!("yun115-expand-cap-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        for i in 0..(MAX_UPLOAD_BATCH + 5) {
            std::fs::write(root.join(format!("f{i}.txt")), b"x").unwrap();
        }
        let result = expand_local_paths(vec![root.to_string_lossy().into_owned()]).unwrap();
        assert_eq!(result.files.len(), MAX_UPLOAD_BATCH);
        assert!(result.truncated);
        let _ = std::fs::remove_dir_all(&root);
    }
}
