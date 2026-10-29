# 视频与本地代理

入口：`src/components/VideoPlayerModal.vue`、`src/api/`（`video.ts`）；Rust 为 `src-tauri/src/video.rs`、`video_proxy.rs`，编排在 `app.rs`，代理生命周期在 `lib.rs`。

- 转码播放、源文件播放、字幕和进度是不同契约；改动时检查接口字段、前端选择和切换后的状态。play 与 subtitle 都以 `pick_code` 为参数（115-Desktop 1.5.6 静态取证），不是 `file_id`；play 请求不传 `definition`，清晰度由响应字典在客户端选择。
- 真实播放地址、下载地址和 pick_code 留在 Rust。播放器只使用本地代理地址；字幕同样不能把上游签名 URL 透传给前端。
- 代理只绑定 `127.0.0.1` 随机端口，通过不透明会话/资源键映射上游 HTTPS。保留 m3u8 改写、嵌套资源、Range、会话关闭与边界校验。
- Tauri CSP 仅为媒体开放 `media-src 'self' http://127.0.0.1:*`，不放开任意前端连接或远程页面。
- 进度保存/读取和续播检查 `watch_end`、seek 时机、清晰度/源切换、关闭时清理。不能为续播失败阻断本来可用的播放。
- 字幕解析、代理和浏览器实际可展示是不同阶段；字幕格式兼容与 WKWebView 播放需实际验证，不能只凭列表接口断言支持。
- 参考应用有外部字幕服务和付费推送，不代表本项目已经接入或应自动接入。

验证重点：代理 URL 隔离、m3u8/Range、会话释放、进度边界；原生 WKWebView 的播放、拖动、切换、字幕与续播单列验收。工作区中的进行中修改先看差异，不以归档中的“尚未实现”回退它。
