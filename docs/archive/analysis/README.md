# 逐功能取证索引

原根目录 `analysis/` 的八份记录，针对 115-Desktop 1.5.6，主要日期为 2026-10-24。每份记录保留原范围、证据和置信级别，含多轮追加的文档应结合后续章节阅读。

| 功能      | 记录                                 | 现行模块入口                                  |
| --------- | ------------------------------------ | --------------------------------------------- |
| 认证/用户 | [auth.md](auth.md)                   | [认证](../../../.agents/modules/auth.md)      |
| 列表/搜索 | [file-list.md](file-list.md)         | [文件](../../../.agents/modules/files.md)     |
| 写操作    | [write-ops.md](write-ops.md)         | [文件](../../../.agents/modules/files.md)     |
| 回收站    | [recycle-bin.md](recycle-bin.md)     | [文件](../../../.agents/modules/files.md)     |
| 下载      | [download.md](download.md)           | [传输](../../../.agents/modules/transfers.md) |
| 上传      | [upload.md](upload.md)               | [传输](../../../.agents/modules/transfers.md) |
| 云下载    | [offline-tasks.md](offline-tasks.md) | [云下载](../../../.agents/modules/offline.md) |
| 视频      | [video.md](video.md)                 | [视频](../../../.agents/modules/video.md)     |

取证证明的是特定参考构建中的结构/行为，不能单独证明当前开放平台契约与本项目端到端可用。特别是上传持久化、视频代理/续播已有后续实现，早期“未实现”不是现行要求；回收站清空与真实账号路径仍需验证。

下一轮新记录先放 `docs/temporary/`，完成后按 [文档归属](../../../.agents/core/documentation-policy.md) 归档，避免在旧章节里无限堆积当前状态。
