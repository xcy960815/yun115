> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../AGENTS.md)。

# 下载链路（Open API）行为对照：115-Desktop 1.5.6

第六轮功能验证记录（2026-10-24）。范围：`/open/folder/get_info`（下载源信息）与
`/open/ufile/downurl`（一次性下载地址）契约核对；下载引擎实现属客户端架构，
仅对照与契约相关的行为。目标与方法同 [offline-tasks.md](offline-tasks.md)。

## 证据表

置信级别：**证实** / **推断** / **未知**。

| #   | 结论                                                                                                                                                                         | 证据（.so 文件偏移）                                                       | 置信                           |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- | ------------------------------ |
| 1   | 下载源走 `GET /open/folder/get_info`，签名 `get_file_info(file_id)`；`pick_code`+`sha1` 是原应用全局的文件身份对（STRM、缩略图、BT 添加、WebDAV 一致使用）                   | 0x3a2130b 区签名；0x3a15719（fn/pc/sha1 读取）、0x3ac7491 区               | 证实                           |
| 2   | `POST /open/ufile/downurl` 表单参数 `pick_code`                                                                                                                              | 0x3a489ac 区（`apick_code` 紧邻端点）                                      | 证实                           |
| 3   | downurl 响应：`data` 为字典，按键遍历取条目，条目 `url.url` 为地址字符串；为空报「下载链接为空/下载地址为空」——与 yun115 解析（按条目 pick_code 匹配后取 `url.url`）结构一致 | Aria2DownloadThread 与批量对话框常量（0x3a584de、0x39251c8、0x3957f57 区） | 证实                           |
| 4   | 下载地址以普通 GET 访问，请求带 `User-Agent`；需要区间哈希时用 `Range: bytes=` + UA 直接请求下载地址                                                                         | 0x3957f57 区（requests + Range + USER_AGENT + sha1）                       | 证实                           |
| 5   | WebDAV 流式场景对下载地址做**带 TTL 的缓存**（`_download_url_cache`）；yun115 每次下载换新地址（一次性语义），差异属场景不同                                                 | webdav_115_provider 常量（0x3ac75b1 区）                                   | 证实（差异）                   |
| 6   | 原应用下载执行器为 aria2（aria2p）/内置引擎（分段+progress_file）/BitComet/IDM 多选；下载后未见对 115 `sha1` 的强制校验常量                                                  | 模块清单与 `选择下载器` UI（0x3b4ef9d 区）                                 | 证实（架构）/ 未知（是否校验） |
| 7   | **重命名扩展名触发二次认证**：`ufile/update` 响应可含 `sign_check`/`sign_key`，客户端按区间下载文件、SHA-1 后携带 `sign_key/sign_val` 重试——yun115 的 rename 未实现该路径    | BatchRenameDialog 常量（0x3957f57 区）                                     | 证实（原应用行为）             |
| 8   | https/重定向/停滞超时为客户端策略（yun115：仅 https、≤5 跳、30 秒停滞；原应用未取证到对应约束常量）                                                                          | —                                                                          | 未知（原应用侧）               |

## 对照结论与修改

**未发现契约缺陷，本轮零代码修改。** yun115 的下载链路与证据吻合：
get_info(file_id) 取源、downurl 表单 {pick_code}、响应 data→条目→url.url、
https 校验。yun115 在下载完成后校验 SHA-1 并原子发布，比原应用已证实的
行为更严格（原应用未见强制校验），保留。

记录的差距与待办：

1. **重命名二次认证**（证据 #7）：属 `ufile/update` 契约，留待写操作轮处理
   （触发条件为扩展名变更类操作，yun115 rename_file 目前不识别
   sign_check/sign_key 响应字段，遇到时会被当作失败——影响面小但真实）。
2. 下载请求不发送 User-Agent（原应用发送）；一次性地址不缓存（与原应用
   WebDAV 场景的差异，语义不同，不改）。
3. 下载地址 host 白名单仍未证实（yun115 维持 https+host 存在校验）。

## 验证

- 本轮无代码改动；按项目验证规则（仅文档）核对 git status 与文件清单。
- 前五轮累积改动（auth.rs 节流 + analysis/auth.md）仍在工作区待提交。

## 未知项

- 原应用内置引擎是否做 SHA-1 完整性校验（未见常量，倾向不校验）。
- downurl 响应条目的完整字段集（仅证实 pick_code 与 url.url 被读取）。
