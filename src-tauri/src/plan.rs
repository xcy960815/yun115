//! 文件夹递归下载计划：逐层分页读取目录，生成经过清洗的相对路径。
//!
//! 计划阶段只读取列表接口，不取 pick_code、SHA-1 或下载地址；路径拼接发生在 core，
//! 单次最多 500 个文件，超过时明确标记截断。

use std::collections::HashSet;

use serde::Serialize;

use crate::app::AppCore;
use crate::download::{PART_SUFFIX, TEMP_DIR_NAME};
use crate::error::CoreError;
use crate::files::{FileFilter, FileOrder, FilesQuery};

const MAX_FOLDER_FILES: usize = 500;
/// 空目录很多时也要有扫描上限，避免一次计划产生过多官方请求。
const MAX_FOLDER_SCAN: usize = 2000;
const PAGE_SIZE: u32 = 500;
const MAX_NAME_BYTES: usize = 200;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderPlanFile {
    pub file_id: String,
    pub name: String,
    pub relative_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderDownloadPlan {
    pub files: Vec<FolderPlanFile>,
    pub truncated: bool,
}

impl AppCore {
    pub async fn plan_folder_download(
        &self,
        folder_id: &str,
    ) -> Result<FolderDownloadPlan, CoreError> {
        let mut stack = vec![(folder_id.to_owned(), Vec::<String>::new())];
        let mut visited = HashSet::new();
        visited.insert(folder_id.to_owned());
        let mut used_paths = HashSet::new();
        let mut files = Vec::new();
        let mut truncated = false;
        let mut scanned_folders = 0usize;

        'folders: while let Some((id, prefix)) = stack.pop() {
            if scanned_folders >= MAX_FOLDER_SCAN {
                truncated = true;
                break;
            }
            scanned_folders += 1;
            let mut offset = 0u64;
            loop {
                let query = FilesQuery {
                    folder_id: id.clone(),
                    offset,
                    limit: PAGE_SIZE,
                    order: FileOrder::FileName,
                    ascending: true,
                    filter: FileFilter::All,
                };
                let page = self.list_files(&query).await?;
                let page_len = page.files.len();
                if page_len == 0 {
                    if page.has_more {
                        return Err(CoreError::INVALID_RESPONSE);
                    }
                    break;
                }
                for (index, file) in page.files.into_iter().enumerate() {
                    if file.is_directory {
                        let name = sanitize_component(&file.name, &format!("folder-{}", file.id));
                        if visited.insert(file.id.clone()) {
                            let mut child_prefix = prefix.clone();
                            child_prefix.push(name);
                            stack.push((file.id, child_prefix));
                        }
                        continue;
                    }
                    let name = sanitize_file_name(&file.name, &file.id);
                    let relative_path = unique_relative_path(&mut used_paths, &prefix, name);
                    files.push(FolderPlanFile {
                        file_id: file.id,
                        name: file.name,
                        relative_path,
                    });
                    if files.len() >= MAX_FOLDER_FILES {
                        truncated = index + 1 < page_len || page.has_more || !stack.is_empty();
                        break 'folders;
                    }
                }
                if !page.has_more {
                    break;
                }
                offset += page_len as u64;
            }
        }

        Ok(FolderDownloadPlan { files, truncated })
    }
}

fn sanitize_file_name(raw: &str, file_id: &str) -> String {
    let mut name = sanitize_component(raw, &format!("file-{file_id}"));
    if name.ends_with(PART_SUFFIX) {
        name.push('_');
    }
    name
}

fn sanitize_component(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for character in raw.chars() {
        if character == '/' || character == '\\' || character.is_control() {
            cleaned.push('_');
        } else {
            cleaned.push(character);
        }
    }
    let trimmed = cleaned.trim();
    let mut name = if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    };
    if name == TEMP_DIR_NAME {
        name.push_str("-dir");
    }
    truncate_utf8(&mut name, MAX_NAME_BYTES);
    if name.is_empty() || name == "." || name == ".." {
        name = fallback.to_owned();
    }
    name
}

fn truncate_utf8(value: &mut String, max_bytes: usize) {
    if value.len() <= max_bytes {
        return;
    }
    let mut end = max_bytes;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value.truncate(end);
}

fn unique_relative_path(used: &mut HashSet<String>, prefix: &[String], leaf: String) -> String {
    let join = |leaf: &str| {
        let mut parts = prefix.to_vec();
        parts.push(leaf.to_owned());
        parts.join("/")
    };
    let original = join(&leaf);
    if used.insert(original.clone()) {
        return original;
    }

    let (stem, extension) = leaf
        .rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .unwrap_or((leaf.as_str(), ""));
    for index in 2..=10_000 {
        let candidate_leaf = if extension.is_empty() {
            format!("{stem} ({index})")
        } else {
            format!("{stem} ({index}).{extension}")
        };
        let candidate = join(&candidate_leaf);
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
    let mut fallback = format!("{original}-{}", used.len());
    while used.contains(&fallback) {
        fallback.push('_');
    }
    used.insert(fallback.clone());
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_names_without_path_separators() {
        assert_eq!(sanitize_component("a/b\\c", "fallback"), "a_b_c");
        assert_eq!(sanitize_component("  ..  ", "fallback"), "fallback");
        assert_eq!(sanitize_component("line\nbreak", "fallback"), "line_break");
        assert_eq!(
            sanitize_component(TEMP_DIR_NAME, "fallback"),
            format!("{TEMP_DIR_NAME}-dir")
        );
        assert_eq!(sanitize_component("   ", "fallback"), "fallback");
    }

    #[test]
    fn keeps_part_suffixes_out_of_temp_name_collisions() {
        assert_eq!(sanitize_file_name("archive.part", "1"), "archive.part_");
        assert_eq!(sanitize_file_name("archive.zip", "1"), "archive.zip");
    }

    #[test]
    fn truncates_long_names_on_character_boundaries() {
        let value = "记".repeat(300);
        let sanitized = sanitize_component(&value, "fallback");
        assert!(sanitized.len() <= MAX_NAME_BYTES);
        assert!(sanitized.is_char_boundary(sanitized.len()));
    }

    #[test]
    fn adds_suffix_for_duplicate_relative_paths() {
        let mut used = HashSet::new();
        assert_eq!(
            unique_relative_path(&mut used, &[], "记录.txt".to_owned()),
            "记录.txt"
        );
        assert_eq!(
            unique_relative_path(&mut used, &[], "记录.txt".to_owned()),
            "记录 (2).txt"
        );
        assert_eq!(
            unique_relative_path(&mut used, &["资料".to_owned()], "记录.txt".to_owned()),
            "资料/记录.txt"
        );
        assert_eq!(
            unique_relative_path(&mut used, &[], "archive.tar.gz".to_owned()),
            "archive.tar.gz"
        );
        assert_eq!(
            unique_relative_path(&mut used, &[], "archive.tar.gz".to_owned()),
            "archive.tar (2).gz"
        );
    }
}
