# 认证与配置

入口：`src/composables/useSession.ts`、`src/pages/LoginPage.vue`、`SettingsPage.vue`；Rust 为 `app.rs`、`auth.rs`、`user.rs`、`keychain.rs`、`storage.rs`，均在 `src-tauri/src/`。

- 启动直接进入主界面，未配置 app_id 也可浏览页面和本地设置；鉴权在受保护业务入口处理。`/setup` 只重定向设置，不恢复首次设置页。
- 用户自己的 app_id 在设置中保存，保存不强制跳转扫码。它是应用标识，不是 token；仍不在仓库内置或借用参考应用身份。
- PKCE、设备码、二维码状态、取消、超时、token 换取与刷新留在 Rust。扫码状态轮询的明确例外为 `https://qrcodeapi.115.com/get/status/`；其他认证请求使用官方开放平台。
- 刷新合并并发，成功后有 10 秒节流；不要为了形式统一删掉并发与节流任一层。变更过期或错误码处理时同时检查凭证清除/保留的分支。
- 会话与 app_id 绑定；变更 app_id、退出、重启恢复都需检查内存和钥匙串一致性。
- 钥匙串 service 为 `com.115free.desktop.next`，account 为 `auth-session`。产品名是 Yun115，不能因此顺手改 service 导致现有会话失联。
- 凭证写入失败必须报错，不回退明文。前端只得到会话展示状态，错误不拼接上游原文。

验证重点：未配置/未登录访问页面、显式登录、取消/过期、刷新节流与并发、退出、重启恢复。真实扫码与接口返回需要真实账号验收；开发样例不算登录证据。
