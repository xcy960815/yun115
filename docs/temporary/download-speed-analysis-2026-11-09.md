# 下载链接速度分析（2026-11-09）

静态取证自 115-Desktop 1.5.6 `app.cpython-311-darwin.so`（无登录、无抓包）。

## 行为

1. 详情抽屉文件 ID 旁「分析下载速度」；无 `pick_code` →「无法获取文件提取码，无法分析下载速度」。
2. `get_info` → `POST /open/ufile/downurl` 取一次性 https 地址。
3. 解析 URL query：`s` 单线程速度（B/s）、`c` 任务线程数、`us` 总速度限制（B/s）、`uc` 总线程数。
4. 弹层「下载链接速度分析」：单线程速度 / 总速度限制 / 总线程数；速度 `round(bytes/1048576, 2)` → MB/s，否则 KB/s。
5. 失败：「获取下载链接失败」；「下载链接中未包含速度限制信息」。

## yun115 约束

下载 URL / pick_code / sha1 不进 IPC；只返回解析后的数字。
