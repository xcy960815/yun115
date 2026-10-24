> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../AGENTS.md)。

# 文件列表、详情与搜索（Open API）行为对照：115-Desktop 1.5.6

第四轮功能验证记录（2026-10-24）。范围：`/open/ufile/files`、`/open/ufile/search`、
`/open/folder/get_info`（详情）契约核对；写操作（delete/move/copy/update）仅顺带取证
参数形态，留待后续轮次。目标与方法同 [offline-tasks.md](offline-tasks.md)。

## 证据表

置信级别：**证实** / **推断** / **未知**。

| #   | 结论                                                                                                                                                                                                               | 证据（.so 文件偏移）                                                          | 置信                                                    |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- | ------------------------------------------------------- |
| 1   | 列表端点 GET `/open/ufile/files`；请求参数含 `cid` `type` `limit` `offset` `suffix` `asc` `o` `custom_order` `stdir` `star` `cur` `show_dir` `nf`（`wo` 即单字符串 "o"）                                           | Api115Client 参数常量（0x3a486af 区）                                         | 证实                                                    |
| 2   | yun115 所发子集（cid/offset/limit/o/asc/custom_order/show_dir/stdir/cur + type/star）与证据完全兼容；`suffix`/`nf` 为原应用额外可选参数                                                                            | 同上                                                                          | 证实                                                    |
| 3   | 列表响应条目字段：`fid`(串) `pid` `fn` `fc`(字符串 "0"=目录/"1"=文件，亦可为数字) `fs` `upt` `uet` `utime` `user_utime` `pc` `ico`；yun115 解析字段为其中核心子集                                                  | webdav_115_provider 解析常量（0x3ac7aea 区）+ parse_file_info（0x3a2130b 区） | 证实                                                    |
| 4   | 列表类别筛选用参数 **`type`**（1 文档/2 图片/4 视频，yun115 取值一致）；星标用 `star`                                                                                                                              | 参数常量 + yun115 对齐                                                        | 证实（参数名）/ 推断（取值 1/2/4 沿官方文档，未见常量） |
| 5   | 搜索端点 GET `/open/ufile/search`；参数 `search_value` `offset` `limit` `cid`(可选) **`fc`**(类别筛选) + 原应用额外的 `file_label`/`gte_day`/`lte_day`；调用方 `search_files(search_value, limit, offset, nf, fc)` | 参数常量（0x3a487c1 区）+ 搜索对话框调用（0x3997312）                         | 证实                                                    |
| 6   | **搜索的类别筛选参数是 `fc` 而非 `type`**（列表才是 `type`）——yun115 原实现搜索发送 `type`，服务端会忽略导致筛选静默失效；已修正为 `fc`                                                                            | 同上                                                                          | 证实                                                    |
| 7   | 列表默认排序 `user_utime`（修改时间）；`o` 取值含 `file_name`/`file_size`/`user_utime`                                                                                                                             | get_file_list 默认值常量（0x3a4a23d 区）+ `user_utime` 常量                   | 证实                                                    |
| 8   | 详情：`GET /open/folder/get_info`，参数 `file_id`（`get_file_info(file_id)`）                                                                                                                                      | 0x3a2130b 区签名 + 0x3a489e4 区端点                                           | 证实                                                    |
| 9   | 响应顶层 `count/offset/limit/path[]`（面包屑 `path` 条目含 cid/name）；分页语义 offset+数量≤count                                                                                                                  | webdav/UI 解析常量 + yun115 一致                                              | 证实（字段名经 webdav 解析器间接证实）                  |
| 10  | 建目录 `folder/add`：`pid`+`file_name`；重命名 `ufile/update`：`file_id`+`file_name`；星标 `ufile/update`：`file_id`+`star`（"1"/"0" 字符串）——与 yun115 完全一致                                                  | 0x3a489e4 区                                                                  | 证实                                                    |
| 11  | （顺带取证，供写操作轮）`ufile/delete`：`file_ids`（逗号拼接）+`parent_id`，附近常量 500；`ufile/move`：`to_cid`，附近常量 300；`ufile/copy`：`nodupli`；`downurl`：`pick_code`                                    | 0x3a487c1–0x3a489e4 区                                                        | 证实（参数）/ 推断（500/300 为批量上限）                |

## 对照结论与修改

本轮发现并修复一处真实缺陷：**搜索类别筛选参数**由 `type` 改为 `fc`
（`SearchQuery::parameters`，测试同步更新）。其余契约全部核实一致：
列表参数子集、响应字段（含 `fc` 字符串/数字双形态兼容）、面包屑、分页语义、
详情端点与参数、建目录/重命名/星标参数。

不修改并记录：`suffix`/`nf` 可选参数不发送（语义未证实）；默认排序为前端选择
（原应用默认 `user_utime`，可在前端对齐，非契约问题）；`ism`/`isv` 字段原应用
WebDAV 解析器不读取，yun115 依赖官方文档读取，未见冲突证据。

## 验证

- `cargo test`：86 通过（`builds_official_search_parameters` 更新为断言 `fc`）。
- `pnpm typecheck`、`pnpm build`：通过。
- 未验证：真实账号下列表/搜索/详情请求（无 app_id/账号）。

## 未知项

- `type`/`fc` 筛选取值 1/2/4 的文档口径（原应用常量区未见该数值表）。
- `suffix`、`nf` 参数语义与取值。
- 搜索结果是否支持 `star` 筛选（原应用搜索未见 star 参数，yun115 搜索的
  Starred 筛选当前不发送参数，行为一致）。
