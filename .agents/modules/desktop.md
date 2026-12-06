# 桌面、设置与打包

入口：`src/App.vue`、`src/pages/SettingsPage.vue`、`src/ui/naive.ts`、`src/styles/`；Rust 为 `src-tauri/src/lib.rs`、`tray.rs`、`storage.rs`，配置为 `src-tauri/tauri.conf.json` 和 `capabilities/default.json`。

- 启动、托盘、关闭到托盘、单实例和窗口状态都在原生层协作；修改关闭行为时区分隐藏、退出与任务清理。
- 深色、浅色、跟随系统需同时检查 Naive UI theme 与 CSS 变量，不能只给单页写固定颜色。
- app_id 按用户决定固定为 `100195471`，设置不再提供更换入口或配置拦截；账号退出与清空本地设置是不同操作。
- Tauri identifier 和钥匙串沿用 `com.115free.desktop.next`。改显示名称不能顺手改应用身份，避免数据、钥匙串、单实例和签名兼容问题。
- 设置由 Rust 原子写入，文件 0600/目录 0700；保留默认值及已存在设置兼容，不读取用户真实配置用于文档示例。
- capabilities 按命令需要授予主窗口最小权限；不引入远程页面、前端 HTTP 插件或关闭 CSP。
- 自绘标题栏使用 macOS `titleBarStyle: Overlay` + `hiddenTitle` + `trafficLightPosition`，38px 的 `AppTitlebar` 横跨侧边栏与内容区；拖拽依赖 `data-tauri-drag-region="deep"` 与 `core:window:allow-start-dragging`，两者缺一不可。
- 设置页搜索框只出现在设置路由，使用前端临时查询；不写路由、本机设置或云端请求，离开设置页清空，结果只对应当前真实可见的设置行。
- 设置页「检查更新」与启动静默检查调用 `tauri-plugin-updater` + `tauri-plugin-process`（端点指向 GitHub Releases `latest.json`）；非桌面环境或仓库尚未发布 `latest.json` 时只给出提示，不伪造可更新状态。
- `pnpm tauri build` 才是桌面打包；`pnpm build` 仅验证前端。签名验证、实际启动、公证和发布分别记录，不互相替代。

验证重点：无配置启动、登录前后导航、关闭/退出、托盘唤醒、主题切换与设置恢复。启动同 bundle ID 发布包可能转发到正在运行的开发实例，不能误当作发布包启动成功。

- `magnet://` 由 `tauri-plugin-deep-link` 在 `tauri.conf.json` 静态注册；macOS 仅打包安装后的 `.app` 可被系统唤起，`pnpm tauri dev` 无法完整验收 scheme。收到链接后亮起主窗并经 `offline:magnet` / `take_pending_magnets` 交给云下载添加表单。
