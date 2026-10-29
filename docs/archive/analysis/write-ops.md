> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../AGENTS.md)。

# 写操作（Open API）行为对照：115-Desktop 1.5.6

第七轮功能验证记录（2026-10-24）。范围：`ufile/delete|move|copy|update`（重命名/星标）
的批量语义与二次认证、`folder/add`（已在前轮证实）。目标与方法同
[offline-tasks.md](offline-tasks.md)。

## 证据表

置信级别：**证实** / **推断** / **未知**。

| #   | 结论                                                                                                                                                                                                                                     | 证据（.so 文件偏移）                                       | 置信                                                                         |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- | ---------------------------------------------------------------------------- |
| 1   | `ufile/delete`：参数 `file_ids`（`w,` 即逗号拼接）+ `parent_id`；附近常量 500，伴随 genexpr 结果聚合且**无校验文案**——判定为客户端静默分块上限（每次 500 个）                                                                            | 0x3a487c1 区（`T02(data,timeout) l500 results <genexpr>`） | 证实（参数与常量）/ 推断（分块语义；对照 rb 接口 1150 有校验文案而此处没有） |
| 2   | `ufile/move`：参数 `file_ids` + `to_cid`；常量 300，同上为静默分块                                                                                                                                                                       | 同上                                                       | 证实 / 推断                                                                  |
| 3   | `ufile/copy`：参数 `file_id`（逗号）+ `pid` + `nodupli`；未见分块常量                                                                                                                                                                    | 同上                                                       | 证实（参数）/ 未知（上限）                                                   |
| 4   | **重命名（扩展名变更类）触发二次认证**：`ufile/update` 响应携带 `sign_check`/`sign_key`；客户端经 downurl 以 `Range: bytes=` 下载区间、SHA-1（Python `hexdigest` 小写）得 `sign_val`，携带 `sign_key`/`sign_val` 重发 update；每文件一轮 | BatchRenameDialog 常量（0x3957f57、0x3958d32 区）          | 证实                                                                         |
| 5   | `ufile/update` 普通参数：重命名 `file_id`+`file_name`；星标 `file_id`+`star`（"1"/"0" 字符串）——前轮已证实，与 yun115 一致                                                                                                               | 0x3a489e4 区                                               | 证实                                                                         |
| 6   | 回收站接口（rb/revert、rb/del）批量上限 1150 为**显式校验**（有文案），与 ufile 系分块不同机制                                                                                                                                           | 0x3a491c8 区                                               | 证实                                                                         |

## 对照结论与修改

前轮已证实 folder/add、update 参数与 yun115 一致。本轮修复两处：

1. **重命名二次认证**（证据 #4）：`rename_file` 现解析 update 响应中的
   `sign_key`/`sign_check`（二者须同时存在），触发时经 `get_download_source` →
   `get_download_url` 以 `Range` 下载区间、校验字节数后 SHA-1（大写十六进制，
   与本 crate 上传路径一致），携带 `sign_key`/`sign_val` 重试一次；再次要求
   认证则报 `INVALID_RESPONSE`（防循环）。原实现会把二次认证响应当作成功并
   返回空文件名——静默失败。`parse_sign_check`/`hex_upper` 自 upload.rs 提出
   为 `pub(crate)` 复用。
2. **delete/move 静默分块**（证据 #1/#2）：`delete_files` 按 500、`move_files`
   按 300 分块发请求并合并逐项结果（`itemized` 取各批与）；任一批失败即返回
   错误（部分结果不丢失语义：前端刷新核对，与现有批处理哲学一致）。
   原实现对 >1150 直接拒绝，且单请求超过服务端分块上限时可能被整体拒绝。

不修改并记录：`copy_files` 未取证到分块常量，维持单请求（≤1150 拒绝）；
`sign_val` 大小写——原应用为小写 `hexdigest`、115-sdk-go 系为大写且均可用
（服务端大小写不敏感为推断），yun115 统一大写；星标操作未取证到二次认证触发
（证据仅扩展名变更场景），`set_star` 不做认证处理。

## 验证

- `cargo test`：88 通过（新增 `parse_update_auth_detects_second_auth_pair`
  覆盖成对出现/普通响应/半缺省三种形态）。
- `cargo fmt --check`、`pnpm typecheck`、`pnpm build`：通过。
- 未验证：真实账号下 delete/move 分块与 rename 二次认证的端到端路径（需账号；
  二次认证的触发条件为扩展名变更类重命名，测试需自建文件）。

## 未知项

- delete 500 / move 300 的分块语义为强推断（常量+无校验文案+genexpr 聚合），
  未取得循环代码的直接证据。
- copy 的批量上限；sign 服务端大小写敏感性。

## 后续取证（2026-10-28）

- `ufile/copy` 的批量上限已由 Nuitka 常量 blob 与反汇编补证：不超过 100 个
  ID 走单请求，超过 100 时按 100 分块（`range(0, len, 100)` + 切片）。证据与
  代码改动见
  [rea-static-findings-2026-10-28.md](../../temporary/rea-static-findings-2026-10-28.md)。
  本文上表 #3 的“未知（上限）”保留为当时结论。
- 其余结论（delete 500 / move 300 / 二次认证 / 1150 校验）未被本轮推翻。
