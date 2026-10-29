> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../AGENTS.md)。

# 视频播放（Open API）行为对照：115-Desktop 1.5.6

第八轮功能验证记录（2026-10-24）。范围：`/open/video/play|history|subtitle` 契约取证
与 Rust API 层实现；播放器 UI、本地代理与 `video_push`（VIP 推送）不在本轮。
目标与方法同 [offline-tasks.md](offline-tasks.md)。

## 证据表

置信级别：**证实** / **推断** / **未知**。

| #   | 结论                                                                                                                                                                                                                        | 证据（.so 文件偏移）                                             | 置信                                                       |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- | ---------------------------------------------------------- |
| 1   | play 响应 `data.video_url` 为「清晰度 → 地址」字典；原应用取默认档（`VideoDefinitionType.HD`），空则报「无法获取视频清晰度信息」；所选档地址经 httpx 拉取后 `_extract_m3u8_url_from_content` 提取真实 `.m3u8`（https 校验） | VideoPlayerDialog 常量（0x3a2e4bb 区）、预览路径（0x3ac5a15 区） | 证实                                                       |
| 2   | 清晰度枚举：原画/4K/1080P/超清/高清/标清（`ORIGINAL/UHD_4K/FHD_1080P/HD_SUPER/HD/SD`）；播放源分「源文件」（直接下载地址）与「转码文件」（m3u8）两模式                                                                      | 设置页常量（0x397a668 区）、`is_source_file`（0x3b0f122 区）     | 证实（枚举与文案）/ 未知（API 请求中的 definition 取值串） |
| 3   | `POST /open/video/history` 参数 `pick_code`(非空)、`time`(≥0)、`watch_end`(0或1)；播放中按 `SAVE_PROGRESS_INTERVAL` 周期保存，另有 `_save_play_start`                                                                       | 校验文案（0x3a48600 区）+ 播放器常量（0x3a2e4bb 区）             | 证实                                                       |
| 4   | subtitle 响应 `data.list[]` 至少含 `sid` 与 `name`；支持过滤内置/同名字幕；另有迅雷外部字幕搜索（`api-shoulei-ssl.xunlei.com`，gcid/md5 参数）——外部服务，本项目不实现                                                      | 0x3a2e82c 区、0x3a487c1 区                                       | 证实                                                       |
| 5   | **原应用播放走本地代理**：`proxy_server_manager` + `use_localhost` + `get_m3u8_proxy_url`，m3u8 内容在本地改写后供播放器——播放 URL 不直接离开本地进程                                                                       | 0x3ac5a15、0x3b0f122 区                                          | 证实（架构）                                               |
| 6   | `video_push` 参数 `op` ∈ {`vip_push`, `pay_push`}（VIP/付费推送续看）                                                                                                                                                       | 校验文案（0x3a490ca 区）                                         | 证实（本轮不实现）                                         |
| 7   | play 请求参数（`file_id`）未在常量区直接出现；进度读取（`get_video_progress`）与 history 端点的关系（GET/POST 同端点）未取得直接证据                                                                                        | 方法表（0x3a4a560 区）                                           | 未知/推断（file_id 按官方文档；进度读取未实现）            |

## 本轮实现

新增 `src-tauri/src/video.rs`（`pub mod`，暂不注册 IPC 命令）：

- `get_video_play_info(file_id)`：解析 `video_url` 字典为清晰度列表，
  逐条校验 https；空字典/http 地址拒绝。**播放地址与下载地址同等敏感，
  只在 crate 内流转**（证据 #5 的本地代理架构同样以此为先决条件）。
- `get_video_subtitle_list(file_id)`：解析 `data.list[]` 的 `sid`/`name`；
  缺 `list` 块返回空列表。
- `save_video_progress(pick_code, time, watch_end)`：参数校验对齐证据 #3。
- 端点常量入 `http.rs`；4 个解析/校验单测（含 serde_json 按 key 排序迭代
  不依赖插入顺序的断言）。

`video_push` 与迅雷字幕（外部服务）不实现；进度读取待证据补齐。

## 后续（播放器轮，需先决策）

前端播放需解决两个边界（原应用的答案都是本地代理）：

1. **播放 URL 暴露**：项目规则「下载 URL 只在 Rust 进程内」。若 webview 直接
   播放 CDN 地址，URL 需过 IPC 且 CSP 需开放 115 域名——与现行安全边界冲突。
   建议方案：Rust 本地 HTTP 代理（127.0.0.1 随机端口，m3u8 内容改写 + Range 透传），
   CSP 仅放行 `media-src http://127.0.0.1:*`，URL 不出进程。
2. 源文件模式（直接播放下载地址）与转码模式的选择、清晰度记忆、断点续播
   （进度读取接口待取证）。

## 第九轮：本地代理播放器（方案 A）实现

依据上节决策采用本地代理方案（原应用同架构）：

- **`src-tauri/src/video_proxy.rs`**：hyper 1.x 服务绑定 `127.0.0.1` 随机端口
  （懒启动，随机会话 ID + 递增 opaque 键，真实 URL 只存于会话表）。
  m3u8 响应按内容类型/URL 后缀识别，整体缓冲后逐行改写：URI 行与
  `URI="…"` 属性（含 `#EXT-X-MAP`）解析为绝对地址（相对路径按 base
  解析）并登记映射，替换为 `/{session}/{key}`；媒体请求透传 `Range`，
  回传 content-type/length/range/etag 等头，字节流以自定义 `Body` 适配器
  转发（reqwest 流非 `Sync`，用仅 `Send` 的 boxed body；`Box<dyn Error>`
  直接作泛型参数会触发 HRTB 限制，改用具体 `ProxyError`）。
- **IPC**（`video_open/video_save_progress/video_close`）：`video_open`
  支持 `transcode`（选清晰度）与 `source`（下载地址直连）两模式，真实
  地址只注册进代理，前端仅获得 `127.0.0.1` 代理 URL；进度保存的
  `pick_code` 在 core 内由 `file_id` 解析，不进入 IPC。
- **前端**：`VideoPlayerModal.vue`（转码/源文件切换、清晰度切换、
  `<video>` 原生播放、30 秒周期/暂停/关闭/看完四种进度保存）、
  FilesPage 视频行「播放」入口；CSP 增加
  `media-src 'self' http://127.0.0.1:*`（未开放任何 115 域名）。
- **依赖**：hyper/hyper-util/http-body-util/futures-core 与 reqwest 传递依赖
  同版本直接使用，Cargo.lock **零新增 crate**；reqwest 启用 `stream`
  feature、tokio 启用 `net` feature。
- 代理路径测试：相对/绝对 URI 改写、`EXT-X-MAP` 属性改写、注释保留、
  非 https 拒绝、绝对路径引用解析（`video_proxy::tests`，5 个用例）。

已知限制：m3u8 改写不处理 `#EXT-X-KEY` 加密流 URI 之外的标签属性
（115 转码流未见加密，遇 `#EXT-X-KEY` 的 `URI=` 也会被改写，但密钥
透传未验证）；断点续播（进度读取）未实现；发布包体积复核待打包时进行。

## 第十轮：断点续播

补齐进度读取证据并实现：

- **取证**：`get_video_progress(pick_code)` 响应经 `data.time` 读取
  （home_interface `_get_video_progress_seconds` lambda 中 `atime·acurrent_time`
  紧跟调用，0x3b0e3c6 区）；原应用打开视频时按 `rememberVideoProgressEnabled`
  开关读取并 seek（外链播放器仅支持 seek 的才续播）。`/open/video/history`
  同端点承担读取（GET）与保存（POST），全 .so 仅一处端点常量。
  响应 `watch_end`（保存侧证实）在读取侧推断为「已看完」标记。
- **实现**：`video.rs` 新增 `get_video_progress`（`state` 为假/缺 `time` 返回
  None；`watch_end` 为真视为已看完不续播）+ 解析测试（记录/看完/无记录三形态）；
  `VideoOpenResult` 增加 `resumeSeconds`（`video_open` 内由 file_id 解析
  pick_code 读取，任一步失败不打断播放返回 None）；播放器
  `loadedmetadata` 时 seek 一次（<5s 不续、距结尾 <10s 不续，
  切清晰度/模式的新会话不重复 seek）。

## 第十三轮：字幕轨

补齐字幕响应证据并接入播放器：

- **取证**：字幕条目含 `url`（下载地址）与 `language`/`title`/`autoload`
  （0x392c3f8、0x3a2eac2 区）；原应用同样经本地代理下发字幕
  （`get_subtitle_proxy_url` + `use_localhost`），支持 `.srt/.ass/.vtt`，
  按名称词干匹配与"仅同名"开关过滤，内置字幕（sid 以 builtin 结尾）可过滤。
- **实现**：`VideoSubtitle` 增加 `url`/`language`（解析层）；代理会话条目
  增加类别（媒体/字幕），字幕整体缓冲——`.srt` 转 WebVTT（时间戳逗号转点、
  补 `WEBVTT` 头）后以 `text/vtt` 下发，`.vtt` 原样；`video_open` 把带 URL
  的字幕登记进同一会话（`register_subtitle`，会话关闭一并清理），返回
  `subtitles[{sid,name,url(代理),language}]`，失败不打断播放。
- **前端**：`<track kind="subtitles">` 挂载 `.srt/.vtt` 轨（浏览器原生字幕
  菜单切换）；ASS 轨不支持（HTML5 track 仅认 WebVTT），不挂载。
- 新增测试：SRT→VTT 转换、VTT 原样、字幕 url/language 解析。

## 验证

- `cargo test`：107 通过；`cargo fmt --check`、`pnpm typecheck`、`pnpm build`：通过。
- 未验证：真实账号下端到端播放/续播/字幕（需账号与真实视频文件）；
  WKWebView 对代理 m3u8 与 `<track>` 的实际渲染行为。

## 未知项

- play 请求 `file_id` 参数与 definition 取值串（"SD"/"HD"…为字典键的推断）。
- 进度读取的响应字段与端点方法。

## 后续取证（2026-10-28）

- play 与 subtitle 的请求参数均为 `pick_code`（`strip()` 后非空），不是
  `file_id`；play 请求不传 `definition`，清晰度由响应 `data.video_url`
  字典在客户端选择。subtitle 超时 5 秒。证据与代码改动见
  [rea-static-findings-2026-10-28.md](../../temporary/rea-static-findings-2026-10-28.md)。
  本文上表 #7 与“未知项”保留为当时结论。
- 未推翻：play 响应字典、清晰度枚举、history 参数与周期保存。
