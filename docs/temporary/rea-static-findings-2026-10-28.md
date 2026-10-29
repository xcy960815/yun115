# 115-Desktop 1.5.6 静态取证补记（2026-10-28）

本轮在无 app_id / 无登录态下继续静态核对参考应用，目标是补齐归档中遗留的
批量上限、视频 play/subtitle 参数与下载 UA 差异。证据全部来自
`/Applications/115-Desktop.app/Contents/Frameworks/app.cpython-311-darwin.so`
（SHA-256 `42d0975297a060a556985a6a13dddea08034b96f80c8c24c6d6929d01f35fecf`）
的字符串表、Nuitka 常量 blob 与反汇编；没有启动应用、没有抓包，也没有请求真实云端。

方法补充：Nuitka 4.3.1 的 constants 段（vmaddr `0x39bc000`，file offset
`59293696`）按「模块名 NUL + uint32 长度 + uint16 数量 + 带标签常量」解码。
`app.services.api_client` 的 845 个常量位于索引 `148..992`，`_mod_consts`
基址 `0x3930720`，访问器缓存从 `0x3932628` 开始。下文常量索引均按此基址换算。

## 证据表

置信级别：**证实**（静态常量/控制流直接表达）/ **推断** / **未知**。

| #   | 结论                                                                                                                                                                     | 证据（文件偏移 / 常量索引）                                                                                                                                                                                    | 置信         |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------ |
| 1   | `copy_files` 对 `file_id` 数量 `<= 100` 走单请求，超过 100 时按 100 分块：`range(0, len, 100)` + `file_ids[i:i+100]`，逐块 `_request_post` 并聚合结果                    | `0x1b2dcd0` `mov w1,#0x64` + `_RICH_COMPARE_LE_CBOOL_LONG_DIGIT`；`0x1b2e074-0x1b2e088` 从 `0x39312e0`（索引 376 = 100）取步长调用 `_BUILTIN_XRANGE3`；`0x1b2e1b8` `_Nuitka_Slice_New`                         | 证实         |
| 2   | `copy_files` 单请求参数：`file_id`（逗号拼接）、`pid`、`nodupli`；端点为 `/open/ufile/copy`                                                                              | 索引 469 = `","`、481 = `"file_id"`、463 = `"pid"`、482 = `"nodupli"`、483 = `"/open/ufile/copy"`；`0x1b2dcf0-0x1b2de20`                                                                                       | 证实         |
| 3   | `_add_offline_url_tasks_in_batches` 的 `batch_size` 为 100；批内 URL 用 `"\n"` 连接                                                                                      | `0x1b45bf0-0x1b45bf4` 索引 376 = 100；`0x1b45edc` `_BUILTIN_XRANGE3`；`0x1b4611c-0x1b4612c` 索引 627 = `"\n"` 调用 `_UNICODE_JOIN`                                                                             | 证实         |
| 4   | `get_video_play_url(pick_code)`：`GET /open/video/play`，参数只有 `pick_code`（`strip()` 后非空校验），没有 `definition`；清晰度由响应 `data.video_url` 字典在客户端选择 | `0x1b40324-0x1b4035c` 索引 491 = `"pick_code"`；`0x1b403c0` 索引 392 = `"_request_get"`；`0x1b403dc` 索引 408 = `"API_BASE_URL"`；`0x1b4044c` 索引 601 = `"/open/video/play"`；`0x1b404a0` 索引 600 = `params` | 证实         |
| 5   | `get_video_subtitle_list(pick_code)`：`GET /open/video/subtitle`，参数 `pick_code`（`strip()` 后非空），超时 5 秒                                                        | `0x1b3ab24-0x1b3ab58` 索引 491；`0x1b3ac48` 索引 560 = `"/open/video/subtitle"`；`0x1b3ac9c` 索引 561 = 5；`0x1b3acc4` 调用 `_request_get`                                                                     | 证实         |
| 6   | 参考应用 API 客户端设置 `User-Agent`，默认值为 115Browser UA；aria2 任务另传 `user_agent`；`_get_user_agent` 允许设置覆盖                                                | `app.common.setting` 字符串 `USER_AGENT`（59914045）→ `Mozilla/5.0 … 115Browser/35.30.0 Chromium/125.0`（59914057）；api_client 常量 240/241 = `"User-Agent"`/`"USER_AGENT"`；aria2 字符串 60816959/60816971   | 证实（差异） |
| 7   | yun115 两个 HTTP client 均发送 `Yun115/<version>`；下载流复用 `stream_client`                                                                                            | `src-tauri/src/http.rs:71,77,163`                                                                                                                                                                              | 证实（现状） |
| 8   | 参考 UA 是否为 115 网关/CDN 的硬性要求：未知。没有账号，无法做运行时对照；参考应用自身允许自定义 UA，说明协议层大概率不依赖该串                                          | —                                                                                                                                                                                                              | 未知         |

补充说明：

- 证据 #1 的 `BUILTIN_FORMAT`（`0x1b40404`）在 play 路径加载了索引 528
  （`"文件秒传成功"`），与实际 URL 拼接语义不符；该处拼接形式未完全还原。
  这不影响 `pick_code` 参数、端点与 `_request_get` 的结论，但不要把该常量
  当作请求字段。
- 证据 #4/#5 与归档 `video.md` 的旧结论（play 参数疑为 `file_id`）冲突；
  以本轮反汇编为准：play 与 subtitle 都使用 `pick_code`。
- 证据 #6 的默认 UA 关联来自 `app.common.setting` 的常量顺序与 api_client
  常量；`_get_user_agent`（`0x2d497c`）从设置字典读取覆盖值，未逐条还原回退分支。

## 本轮代码改动

1. `src-tauri/src/files.rs`：`copy_files` 按 `COPY_CHUNK = 100` 分块，
   逐块解析并合并 `BatchMutationResult`；与参考应用一致，≤100 时仍是一次请求。
   原实现最多 1150 个 ID 单请求发送，超过参考应用的分块边界。
2. `src-tauri/src/video.rs`：`get_video_play_info` / `get_video_subtitle_list`
   参数由 `file_id` 改为 `pick_code`；抽出 `validate_pick_code` 统一
   play/subtitle/history 的非空、长度与 NUL 校验。
3. `src-tauri/src/app.rs`：`video_open` 在 core 内按 `file_id` 解析一次
   `pick_code`，供 play、subtitle、续播读取共用；源文件模式复用同一
   `DownloadSource`，不再重复请求。
4. 云下载未改：`MAX_ADD_URLS = 50`，单请求始终 ≤50，低于参考应用的 100
   分块阈值；保留 `\n` 连接（与证据 #3 一致）。
5. 下载 UA 未改：参考 UA 与 115Browser 绑定，当前项目使用
   `Yun115/<version>`；在取得“网关/CDN 拒绝非参考 UA”的运行时证据前，
   不把伪装 UA 当作修复。

## 验证

- `cargo test --manifest-path src-tauri/Cargo.toml`：112 通过（新增
  `video::tests::play_and_subtitle_validate_pick_code`）。
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`：
  通过。
- `cargo fmt --check`：通过。
- `pnpm typecheck`、`pnpm build`、ESLint、Prettier、`git diff --check`：
  通过。
- 未验证：真实账号下的 copy 分块、play/subtitle 的 `pick_code` 请求与
  下载 UA 行为；这些都需要 app_id 与账号。

## 剩余未知

- 参考 UA 是否影响 115 网关或下载 CDN 的接受度。
- copy 分块失败时的部分结果语义（参考应用聚合逐批结果；yun115 任一批失败
  即返回错误，前端刷新核对）。
- play 响应 `data.video_url` 的完整清晰度键集合与 `definition` 选择策略
  （本轮只证实请求不带 `definition`）。
