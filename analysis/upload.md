# 上传（Open API）行为对照：115-Desktop 1.5.6

第二轮功能验证记录（2026-10-24）。范围：Open API 上传最小链路（init/get_token/resume、
OSS 落地、回调验证）；文件夹结构保留、任务持久化、断点续传、重试机为后续差距项。

目标与分析方法同 [offline-tasks.md](offline-tasks.md)：证据来自
`app.cpython-311-darwin.so` 常量流（文件偏移）与字符串表，未使用反编译伪代码；
未做运行时观察。

## 证据表

置信级别：**证实** / **推断** / **未知**。

| #   | 结论                                                                                                                                                                                                                                                         | 证据（.so 文件偏移）                                                               | 置信                                     |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------- | ---------------------------------------- |
| 1   | 端点 `/open/upload/init`、`get_token`、`resume` 与 yun115 一致                                                                                                                                                                                               | 0x3a48aea 区                                                                       | 证实                                     |
| 2   | init 参数：`file_name` `file_size` `target` `fileid` `preid` `pick_code`(可选) `sign_key` `sign_val`；另发送 `topupload`（校验取值 ∈{-1,0,1,2}，`T4(-1,0,1,2)`）                                                                                             | 0x3a48c44 区参数序列与校验文案；init_upload 完整签名 0x3a4b584                     | 证实                                     |
| 3   | `target` 必须以 `U_1_` 开头（错误文案「target格式错误，应以'U_1_'开头」）                                                                                                                                                                                    | 0x3a48b9c 区                                                                       | 证实                                     |
| 4   | `preid` 预哈希取前 128 KiB（常量对 `131072/131071`）                                                                                                                                                                                                         | 0x3abb620 区 `l\x80\x80\x08 l\xff\xff\x07`；api_client 处 `l\x80\x80\x08`          | 证实                                     |
| 5   | init `status==2` 为秒传（「文件秒传成功」）；`status∈{6,7,8}` 触发 sign_check 二次认证（`split('-')` 区间 SHA-1 后携带 `sign_key/sign_val` 重发 init），带防循环计数                                                                                         | `T3(6,7,8)→_handle_second_auth` 0x3abb648 区；「二次认证失败」「二次认证循环过多」 | 证实                                     |
| 6   | resume 参数：`file_size`（非负）`target` `fileid` `pick_code`（`user_id` 为多账号路由）                                                                                                                                                                      | resume_upload 签名 `T5` 0x3a79067 区前置；校验文案 0x3a48aea 区                    | 证实                                     |
| 7   | get_token 返回 STS 凭证（endpoint/AccessKeyId/AccessKeySecret/SecurityToken/expiration）；原应用按 `expire_ts` 缓存 token 复用                                                                                                                               | upload_manager `_ensure_oss_token` 常量（0x3ab8d7f 区）；字段名与 oss2 STS 一致    | 证实（行为）/ 推断（字段名经 oss2 间接） |
| 8   | **OSS 回调结果内嵌在带回调头请求（PUT / multipart complete）的响应体**：`{"state":…,"data":{"pick_code":…}}`；原应用解析之，state 为假时报「上传完成但115回调失败」，响应为空时报「OSS上传成功，但115回调响应为空」                                          | upload_oss_support `parse_oss_callback_response` 常量（0x3ac20f9 区）              | 证实                                     |
| 9   | OSS 客户端为 **oss2 SDK**（非经典 XML 手写）：`determine_part_size`（带 preferred/saved part size，续传时保持分片一致性）、`PartInfo`、`enable_crc=False`、自定义大块 HTTPAdapter；分片续传 `merge_part_infos(local_parts, remote_parts)` 合并本地与远端分片 | 0x3ac20f9–0x3ac2c3d 区                                                             | 证实                                     |
| 10  | 重试状态机：`SecurityTokenExpired/ExpiredToken` → 刷新 token 重试；`NoSuchUpload` → 重新 init；网络错误（-2/timeout/reset/broken pipe）→ 网络重试                                                                                                            | `OSS_RETRY_ACTION_*` 常量（0x3ac20f9 区）                                          | 证实                                     |
| 11  | 任务持久化：SQLite `upload_tasks.db`（WAL），字段含 upload_id、uploaded_parts、oss_bucket/object_key、resume_info、saved_part_size、is_folder、folder_id_mapping 等；断点记录含 `source_mtime_ns`（文件变更失效）                                            | upload_manager 常量（0x3ab8d7f 区）                                                | 证实                                     |
| 12  | 文件夹上传保留目录结构：`FolderUploadPlanner.scan_folder_structure` 规划 folders/files，按 folder_id_mapping 建目录后逐文件上传；跳过隐藏文件                                                                                                                | upload_support 常量（0x3ac2c3d 区）                                                | 证实                                     |
| 13  | 状态词汇：WAITING/HASHING/UPLOADING/PAUSED + completed/failed/cancelled；旧值回退 WAITING                                                                                                                                                                    | `_LEGACY_STATUS_MAP`（0x3ab8d7f 区）                                               | 证实                                     |

## 对照结论与修改

已证实一致（无需改）：三端点、init 七参数、`U_1_` 前缀、128 KiB 预哈希、
status 2/6/7/8 语义、sign_check 区间哈希、resume 四参数。

本轮修复的真实缺陷（原实现只看 HTTP 状态码）：

1. **OSS 回调未验证**。OSS 回调失败时返回 HTTP 203（reqwest `is_success()` 判 2xx
   为成功），且 200 响应体携带 115 回调结果需要检查 `state`——原实现会把
   「回调失败、文件未入盘」的上传报成成功。新增 `verify_callback_response` /
   `parse_callback_body`：非 200 报 `UPSTREAM_REJECTED`；响应体 JSON 的 `state`
   为假报 `UPSTREAM_REJECTED`；解析 `data.pick_code`。应用于队列单文件 PUT、
   `stage_local_file` 的 PUT 与 multipart complete 三处。
2. `stage_local_file`（BT 种子上传）优先采用回调数据中的 `pick_code`（115 落库后
   的权威值），缺失时回退 init 返回值。

不修改并记录的差距（原应用有、MVP 无）：`topupload` 参数不发送（取值语义未证实，
115-sdk-go 同样不发送，推断可选）；文件夹结构保留、SQLite 任务持久化与分片续传、
STS 过期/NoSuchUpload 重试机、token 缓存、`enable_crc`（yun115 未启用 CRC，无差异）。
分片阈值（yun115 ≤20 MiB 走整文件 PUT）与原应用（oss2，阈值/preferred 未知）不同，
属策略差异。

## 第十一轮：保留文件夹结构上传

对齐原应用 FolderUploadPlanner（证据 #12）：拖放目录不再扁平展开。

- **展开计划**（`expand_local_paths` 重写）：返回 `files[{path, relativePath,
relativeDir}]` 与按深度排序的 `folders`；跳过符号链接与隐藏文件
  （`.` 开头）；多目录根拖放用根目录名作前缀避免相对路径冲突；
  直接拖入的文件保持裸文件名（relativeDir 为空）。
- **云端目录映射**（`ensure_relative_dir`/`ensure_subfolder`）：入队时按
  相对目录逐级解析——先扫描父目录列表找同名子目录（最多 3 页×200，
  防重复拖放产生重名目录），找不到才 `folder/add` 创建；批内缓存
  path→id 映射。目录链校验拒绝空段/`.`/`..`/反斜杠/超长。
- **任务展示**：UploadTask/View 增加 `relativePath`；传输页任务名显示
  相对路径（悬停仍显示本地绝对路径）。
- **IPC**：`upload_enqueue` 收 `items[{localPath, relativeDir, relativePath}]`，
  命令层经 `AppCore::upload_access_token` 取令牌；目录解析失败逐项报错。

已知限制：目录查找仅扫 3 页（600 项）——父目录条目极多时可能误建重名
目录（创建非破坏性）；目录创建无并发去重（单批串行解析，批间重复拖放
靠查找兜底）；上传任务持久化仍未实现（重启丢队列）。

## 验证

- `cargo test`：102 通过（结构化展开 5 个新用例：嵌套目录、隐藏文件跳过、
  多根前缀、裸文件、路径校验）。
- `cargo fmt --check`、`pnpm typecheck`、`pnpm build`：通过。
- 未验证：真实账号上传与目录创建（无 app_id/账号）；OSS 203 与回调失败
  路径仅单测覆盖解析层。

## 未知项

- `topupload` 的语义与原应用实际发送值（字符串证据只有取值域 {-1,0,1,2}）。
- 原应用分片的 preferred size 数值与整文件 PUT 阈值（在编译代码内，本轮未取）。
- 回调响应体在 multipart complete 场景的完整字段集（仅证实 state/data/pick_code）。
