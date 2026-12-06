# 115-Desktop 1.5.6 下载/上传/云下载右键菜单与操作对照（2026-12-06）

本轮围绕下载管理、上传管理与云下载页面的右键菜单及关联操作，静态取证自
`/Applications/115-Desktop.app/Contents/Frameworks/app.cpython-311-darwin.so`
（应用版本 `1.5.6`，SHA-256 `42d0975297a060a556985a6a13dddea08034b96f80c8c24c6d6929d01f35fecf`）的
Nuitka 4.3.1 `constants` 段（段文件偏移 `59293696` / `0x388c000`）。未启动参考应用、未登录、未抓包。

## 目标模块常量块偏移

| 模块                                         | 常量块文件偏移          | 长度（字节） |
| -------------------------------------------- | ----------------------- | ------------ |
| `app.view.download_interface`                | `0x3aec6ba`（61785786） | 13009        |
| `app.view.upload_interface`                  | `0x3b761ec`（62349804） | 13471        |
| `app.view.offline_interface`                 | `0x3b4efbc`（62189500） | 37012        |
| `app.services.download_manager`              | `0x3a690c2`（61247682） | 26928        |
| `app.services.upload_manager`                | `0x3ab8d9f`（61574559） | 31899        |
| `app.components.offline_filter_dialog`       | `0x39c7cb2`（60587186） | 2061         |
| `app.components.export_offline_links_dialog` | `0x3987120`（60322080） | 1073         |
| `app.components.magnet_preview_dialog`       | `0x39afac9`（60488393） | 4994         |

## 证据表

置信级别：**证实**（模块常量与方法名直接表达）/ **推断** / **未知**。

| #   | 参考应用行为                                                                                                                                                                                                          | 证据（模块 / 常量与方法符号）                                                                                                                                                                                                                                                                                                                                                                            | 置信 |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---- |
| 1   | **下载页操作与菜单**：`全部开始`、`全部暂停`、`开始`、`暂停`、`清空已完成`、`移除`、`移除并删除文件`、`打开文件夹`、总速度与单任务速度列、`Delete`/`Backspace` 快捷移除、行双击（已完成打开，缺失提示是否重新下载）   | `app.view.download_interface`（`startAllAction`、`pauseAllAction`、`startAction`、`pauseAction`、`clearCompletedAction`、`removeTaskAction`、`removeWithFileAction`、`openFolderAction`、`totalSpeedLabel`、`Key_Delete`/`Key_Backspace`、`handle_completed_file_missing`）；`app.services.download_manager`（`start_all_tasks`、`pause_all_tasks`、`remove_downloads_batch`、`remove_completed_tasks`） | 证实 |
| 2   | **上传页操作与菜单**：`全部开始`、`全部暂停`、`开始`、`暂停`、`清空已完成`、`打开文件夹`、`移除`、总速度与单任务速度、`Delete`/`Backspace` 移除、行双击暂停/继续                                                      | `app.view.upload_interface`（`startAllAction`、`pauseAllAction`、`startAction`、`pauseAction`、`clearCompletedAction`、`openFolderAction`、`removeTaskAction`、`totalSpeedLabel`、`Key_Delete`/`Key_Backspace`、`mouseDoubleClickEvent`）；`app.services.upload_manager`（`remove_uploads`、`clear_completed_tasks`）                                                                                    | 证实 |
| 3   | **云下载页右键菜单与快捷键**：`查看`（`Enter` / 双击）、`星标`、`下载`（`Ctrl+D`）、`复制链接`（`Ctrl+C`）、`重试`、`删除`（`Backspace`）、`筛选`、`导出链接`、`清空已完成/已失败/进行中/全部`、`刷新`、`Ctrl+N` 新建 | `app.view.offline_interface`（`_initContextMenu`、`viewAction`/`Key_Return`、`starAction`、`downloadAction`/`Ctrl+D`、`copyLinkAction`/`Ctrl+C`、`retryAction`、`deleteAction`/`Backspace`、`filterAction`、`export_all_links`、`clear_tasks_with_dialog`、`refreshAction`、`newTaskShortcut`/`CTRL+Key_N`）                                                                                             | 证实 |
| 4   | **云下载查看与下载目录判定**：按 `file_category` 区分文件/文件夹；`view_selected_tasks` 通过 `navigateToFolderSig` 跳往云盘目录；内置下载走 `get_info` → `add_download_task`                                          | `app.view.offline_interface`（`_is_completed`、`file_category`、`navigateToFolderSig`、`wp_path_id`、`_download_offline_with_builtin`）                                                                                                                                                                                                                                                                  | 证实 |
| 5   | **云下载重试语义**：仅失败任务，确认「重试将删除原任务并重新添加到离线下载队列！注意：重试任务仍需消耗离线配额」后调 `delete_offline_task`，再按 `wp_path_id` 分组调用 `add_offline_url_tasks`                        | `app.view.offline_interface`（`_perform_retry_tasks`、`failed_task_ids`、`failed_wp_path_ids`、`directory_groups`、`delete_offline_task`、`add_offline_url_tasks`）                                                                                                                                                                                                                                      | 证实 |
| 6   | **云下载筛选**：类型支持 `名称`、`名称正则`（`re.search` 忽略大小写）、`哈希`、`链接`；状态支持 `全部`、`已完成`、`已失败`、`进行中`；扫描前 N 页                                                                     | `app.components.offline_filter_dialog` + `app.view.offline_interface`（`OfflineFilterDialog`、`max_scan_pages`、`re.IGNORECASE`、`info_hash`）                                                                                                                                                                                                                                                           | 证实 |
| 7   | **云下载导出链接**：选择 `导出未完成` / `导出已完成` / `导出全部`，分页拉取后导出 CSV                                                                                                                                 | `app.components.export_offline_links_dialog` + `app.view.offline_interface`（`ExportOfflineLinksDialog`、`unfinished`/`finished`/`all`、`magnet:?xt=urn:btih:`）                                                                                                                                                                                                                                         | 证实 |

## 明确排除项（边界外）

以下参考应用菜单项因超出本项目 Open API、CSP 或安全边界，本轮刻意不实现：

1. **磁力预览（`magnetPreviewAction`）**：`app.components.magnet_preview_dialog` 请求第三方 `https://whatslink.info/api/v1/link` 及外部图床，超出官方 `/open/...` 接口与前端 CSP 边界。
2. **外部下载器（`BitComet` / `Aria2` / `IDM`）**：`yun115` 仅使用内置 Rust 下载引擎，不向外推送或泄露下载直链。
3. **百宝箱子系统（`生成Strm` / `文件夹清理`）**：属独立扩展功能，不在本轮下载/云下载菜单范围。
4. **清除数据库（`clearDatabaseAction`）**：属调试级破坏性入口，不向用户提供清空本地任务记录的快捷菜单。
5. **上传/下载失败子文件详情弹窗与日志导出**：`yun115` 目录上传与批量下载已将每个文件拆为独立任务行并展示行级 `error.message`，无折叠父任务的子文件失败列表结构。

## 未验证边界

- 参考应用的全部结论均来自静态常量与方法符号分析，未在登录态下实测运行时分支。
- 本项目对齐实现的功能（速度估算、批量移除/清空、云下载查看/下载/星标/复制/重试/筛选/导出）仍需真实 115 账号在原生 Tauri 窗口中端到端验证。
