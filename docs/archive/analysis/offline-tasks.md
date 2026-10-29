> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../AGENTS.md)。

# 云下载（离线任务）行为对照：115-Desktop 1.5.6

第一轮功能验证记录（2026-10-24）。范围：离线任务列表与状态模型 + 添加链接任务最小流程；
BT 添加细节、导出、重试、重复任务处理不在本轮。

## 目标与分析方法

- 原应用：`/Applications/115-Desktop.app` 1.5.6（`com.shimily.115-desktop`）。
  PyInstaller 打包的 Python 3.11 / PySide6 应用；业务逻辑在
  `Contents/Frameworks/app.cpython-311-darwin.so`（66.5 MB arm64，Nuitka 编译，无 .pyc 主逻辑）。
- REA `open_binary` 绑定该 .so（SHA-256
  `42d0975297a060a556985a6a13dddea08034b96f80c8c24c6d6929d01f35fecf`）。
  证据为 .so 内常量流（文件偏移）与字符串表；Nuitka 编译伪代码不可作结论来源，
  本轮所有结论均来自常量证据，未使用伪代码。
- 原应用为双客户端架构：`ApiExternalClient`（开放平台 `/open/`）与
  `Api115Client`（Cookie/Web 接口，`webapi.115.com`、`115.com/web/lixian/` 等），
  按 `has_cookie` 选择；离线功能两条路径都存在。yun115 只走开放平台路径，不受影响。

## 证据表

置信级别：**证实**（常量直接表达）/ **推断**（有依据）/ **未知**。

| #   | 结论                                                                                                                                                          | 证据（.so 文件偏移）                                                                                                                    | 置信                                                            |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| 1   | 离线 7 端点与 yun115 完全一致：`get_task_list` `get_quota_info` `add_task_urls` `del_task` `clear_task` `torrent` `add_task_bt`（`/open/offline/`）           | 端点常量串（多处，如 0x3a491c8 区）                                                                                                     | 证实                                                            |
| 2   | `clear_task` 的 `flag` 允许 0–5，choices 表逐项标注语义：0 已完成(不删源文件)、1 全部(不删源文件)、2 失败、3 进行中、4 已完成(删除源文件)、5 全部(删除源文件) | 0x3acf2b9 `T·w0·u清空已完成（不删除源文件）…T·w5·…`；另有校验文案 `flag参数必须为0-5之间的整数`（0x3a492b0 区）                         | 证实                                                            |
| 3   | 任务状态映射：已完成=2、已失败=-1、进行中=1、分配中=0                                                                                                         | 筛选对话框常量字典 `D4{已完成,已失败,进行中,分配中}→l2,q-1,l1,l0`（0x3b52768）；状态单元格标签 下载失败/分配中/下载成功（0x3b529a0 区） | 证实（数值）/ 推断（status=1 的单元格文案疑为百分比，见未知项） |
| 4   | `del_task` 参数 `info_hash`（非空）+ `del_source_file`（必须 0 或 1）                                                                                         | 0x3a492b0 区校验文案与参数名                                                                                                            | 证实                                                            |
| 5   | `add_task_urls` 参数 `urls`（非空）+ `wp_path_id`；添加前做 HTML 反转义（`html.unescape`）并去零宽字符（`remove_zero_width_chars`）                           | 0x3a492b0 区；0x3b525b1 区 `_process_ed2k_links`/`remove_zero_width_chars`                                                              | 证实                                                            |
| 6   | 原应用添加多链接时分批（`_add_offline_url_tasks_in_batches`，`batch_size`、逐批结果统计、部分失败汇总）                                                       | 0x3a492b0 区                                                                                                                            | 证实（行为存在）/ 未知（batch_size 数值）                       |
| 7   | `torrent` 参数 `torrent_sha1`（非空）+ `pick_code`；`add_task_bt` 参数含 `wanted`、`save_path`（另有 info_hash/torrent_sha1/pick_code/wp_path_id 上下文可见） | 0x3a492b0 区、MCP 封装层 0x3a948fe 区                                                                                                   | 证实                                                            |
| 8   | `get_task_list` 请求参数 `page`（默认 1）；MCP 封装层只暴露 `page`                                                                                            | 0x3b525b1 `T2(page,1)`；0x3a948fe                                                                                                       | 证实                                                            |
| 9   | 任务表格列：任务名称、任务大小、添加时间、任务状态；代码读取字段 `percentDone`、`add_time`、`status`、`name`、`size`                                          | 表头与代码标识符相邻出现（0x3b5290b 区）                                                                                                | 证实                                                            |
| 10  | 读取的响应字段（UI/导出路径）：`info_hash` `name` `size` `percentDone` `status` `url` `add_time` `file_id`；导出用 `url` 或以 `info_hash` 组装磁力链          | 0x3b52fb5（导出）、0x3a2130b（Api115Client 路径）                                                                                       | 证实                                                            |
| 11  | 配额展示「本月配额：剩 X/总 Y 个任务」，与 `{count=总, surplus=剩}` 一致；yun115 解析 `{count,used,surplus}` 相容                                             | UI 文案（0x3b4ef9d 区）                                                                                                                 | 证实（展示）/ 推断（字段名与 used 未直接见常量）                |
| 12  | 原应用列表为「多页拉取 + 本地筛选/分页」（`max_scan_pages`、本地 pager、名称/哈希/链接搜索）；yun115 为服务端分页                                             | 0x3b525b1 区                                                                                                                            | 证实（行为差异，属产品取舍）                                    |

另：原应用完整 `/open/` 端点清单（本轮顺带取证，供后续轮次用）：
auth（authDeviceCode/deviceCodeToToken/refreshToken）、folder/add、folder/get_info、
ufile（files/copy/move/delete/downurl/search/update）、upload（init/get_token/resume）、
rb（list/revert/del）、offline ×7、user/info、video（play/history/subtitle/video_push）。

## 本轮代码修改

1. `src-tauri/src/offline.rs`
   - `OfflineClearFlag` 从 3 个值扩至 6 个（新增 `InProgress=3`、`DoneWithFile=4`、`AllWithFile=5`），
     语义按证据 #2，注释标注证据位置。
   - `normalize_urls` 增加添加前清理：去零宽字符（U+200B–200F、U+202A–202E、U+2060–2064、U+FEFF）
     与 HTML 实体解码（`&amp;` 等五个命名实体 + 十进制/十六进制数字实体；不复制完整实体表，局限见下）。
   - 模块与字段注释更新为已核实语义（原 elevengo 推断性注释替换）。
2. `src/api/desktop.ts`：`OfflineClearFlag` 联合类型同步扩展。
3. `src/pages/CloudDownloadPage.vue`：新增「清空进行中…」按钮（对齐原应用四种清空入口）；
   确认弹窗文案对含删源文件的变体给出明确警告（4/5 目前无 UI 入口，仅 API 层可用）。

## 验证

- `cargo test --manifest-path src-tauri/Cargo.toml`：85 通过（含新增 3 个 URL 清理用例、
  扩展后的 flag 序列化用例）。
- `pnpm typecheck`：通过。
- 未验证：真实账号下的接口行为（无 app_id/账号）；UI 手动路径（需登录态）。

## 后续取证（2026-10-28）

- `_add_offline_url_tasks_in_batches` 的 `batch_size` 已补证为 100，批内 URL
  用 `"\n"` 连接。证据与代码影响见
  [rea-static-findings-2026-10-28.md](../../temporary/rea-static-findings-2026-10-28.md)；
  文末“未知项”保留为当时记录。yun115 的 `MAX_ADD_URLS = 50` 低于该阈值，
  未改分块逻辑。

## 未知项与限制

- `batch_size` 数值与批内 `urls` 连接符（yun115 沿用 `\n`，elevengo 一系惯例；原应用值在编译代码内，
  Ghidra 对该 .so 的分析在本轮未完成，未取到）。
- status=1（进行中）在原应用状态单元格的具体文案（疑为百分比文本；标签常量区只见
  下载失败/分配中/下载成功 三组）。
- 界面层第二个字典 `{全部:None, 已完成:11, 已失败:9, 进行中:12}`（0x3b525b1）数值 11/9/12 语义未明
  （疑与 `stat_code` 统计相关）；以及 api_client 路径中的 `stat` 局部变量，均不影响请求契约。
- HTML 实体解码只覆盖常见实体，非 Python `html.unescape` 全表。
- `delete_file_id`（Web 接口字段）在 .so 中出现 6 次，属 Cookie 路径；yun115 走开放平台
  `del_task`（info_hash+del_source_file），不涉及。
- 所有证据为静态常量；未做运行时抓包（原应用启动、登录与流量观察需要真实账号，未授权前不执行）。
