> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../AGENTS.md)。

# 登录链路与用户信息（Open API）行为对照：115-Desktop 1.5.6

第五轮功能验证记录（2026-10-24）。范围：PKCE 扫码登录全链路
（authDeviceCode → 扫码状态轮询 → deviceCodeToToken → refreshToken）与
`/open/user/info`。目标与方法同 [offline-tasks.md](offline-tasks.md)。

## 证据表

置信级别：**证实** / **推断** / **未知**。

| #   | 结论                                                                                                                                                                                                   | 证据（.so 文件偏移）                                     | 置信                                                                                    |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| 1   | 三个 host 与 yun115 一致：`passportapi.115.com`（auth 三端点）、`qrcodeapi.115.com`（扫码状态）、`proapi.115.com`（user/info 及其余 /open/）                                                           | Api115Client 基址常量（0x3a49ddb 区）                    | 证实                                                                                    |
| 2   | `POST /open/authDeviceCode`：PKCE（`_generate_code_verifier`/`_generate_code_challenge`），请求含 `code_challenge` 与 `code_challenge_method=sha256`；响应 `data.uid`/`time`/`sign`（另取二维码内容）  | 0x3a48282 区参数与响应常量                               | 证实（code_challenge 对）/ 推断（`client_id` 参数名未在常量区直接出现，按官方文档发送） |
| 3   | 扫码状态 `GET /get/status/`（qrcodeapi），参数由 `uid`/`time`/`sign` 局部量构造；超时常量 30 秒                                                                                                        | 同上（`l\x1e`=30 与 params 元组）                        | 证实（参数来源为局部量推断为同名 query）/ yun115 用 65 秒（策略差异）                   |
| 4   | 扫码状态响应 `{state(缺省 0), status(缺省 0), message(缺省 "")}`；UI 状态模型：等待扫码 → 扫码成功请在手机确认 → 正在登录 →（已取消/已失效，点击刷新）→ 登录成功；取消/失效标签旁存在负数常量 `q`(=-1) | QRCodePollingThread 文案（0x39abfb3 区）+ 响应缺省值元组 | 证实（模型与响应缺省）/ 数值 0/1/2/-1/-2 仍以官方文档为准（间接旁证）                   |
| 5   | `POST /open/deviceCodeToToken` 响应 `access_token`/`refresh_token`（缺省空串则报「未获取到访问令牌」）；`expires_in` 字段未见常量（按文档解析）                                                        | 0x3a48282 区                                             | 证实（两字段）/ 推断（expires_in、请求参数 uid+code_verifier 按文档）                   |
| 6   | `POST /open/refreshToken`：请求携带 `refresh_token`（无则报「刷新令牌不存在」）；TransportError 有重试；**距上次刷新不足 10 秒跳过刷新**（`_last_refresh_time` + `l\x0a`）                             | 0x3a48600 区                                             | 证实                                                                                    |
| 7   | token 过期 → 「登录信息已过期，请重新登录」并广播信号                                                                                                                                                  | tokenExpiredSig 常量                                     | 证实                                                                                    |
| 8   | `GET /open/user/info` 响应 `user_id`(串)/`user_name`(串)/`vip_info.level_name`；level_name 缺省时原应用显示「原石会员」；yun115 解析的 `rt_space_info.all_use/all_total.size` 未见常量（按官方文档）   | 0x3a48300 区                                             | 证实（三字段）/ 推断（空间字段）                                                        |
| 9   | 原应用另有一条 Cookie 扫码登录流程（`login_with_qrcode`→获取 Cookie），与开放平台流程并存；多账号切换、QPS 限流器（RateLimiter）、自定义 client_id 模式为原应用独有                                    | 0x39ec5f7 区、AccountManager 常量                        | 证实（存在）/ 未知（细节未展开）                                                        |

## 对照结论与修改

yun115 的认证与用户信息实现与证据**全面一致**：host 划分、PKCE sha256、
authDeviceCode 响应字段、扫码状态模型（Waiting/Scanned/Confirmed/Canceled/Expired）、
token 对解析、user/info 核心字段、过期清理语义均吻合，未发现契约缺陷。

本轮补齐一处证据支持的行为：

1. **refreshToken 10 秒节流**（证据 #6）：刷新成功后 10 秒内即使仍满足提前量
   （60 秒 margin）也不再发起刷新，返回当前 token。防御服务端返回极短
   `expires_in` 时 yun115 原实现会在每次取 token 时连续刷新的风暴。
   新增 `REFRESH_THROTTLE` 与 `AuthState.last_refresh_at`，附单测覆盖
   「窗口内不发起网络请求、窗口外恢复刷新路径」。

不修改并记录：`client_id`/`uid+code_verifier` 请求参数名未在常量区直接出现
（按官方文档，推断级）；扫码状态轮询超时 65s vs 原应用 30s（策略差异）；
「原石会员」缺省文案不复制（yun115 缺省显示为空）；多账号/Cookie 登录为
原应用独有，不在本项目范围。

## 验证

- `cargo test`：87 通过（新增 `refresh_throttle_returns_current_token_within_window`）。
- `cargo fmt --check`、`pnpm typecheck`、`pnpm build`：通过。
- 未验证：真实 app_id 扫码登录、真实 token 刷新与过期路径（需账号）。

## 未知项

- authDeviceCode/deviceCodeToToken 请求参数名在原应用常量区的直接证据
  （client_id 尤其；原应用的 client_id 来自其自身配置 `apiClientIdMode`）。
- 扫码状态数值 (-2) 的语义（yun115 归入取消，未见反证）。
