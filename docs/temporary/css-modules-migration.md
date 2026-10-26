# CSS Modules 迁移说明（2026-10-26）

页面样式改为 Vue 侧 CSS Modules / scoped 导入；全局仅保留令牌、重置与 Naive 传送门遮罩。详见 [.agents/standards/frontend-page-patterns.md](../../.agents/standards/frontend-page-patterns.md)「样式加载约定」。

仍全局的文件：

- `src/styles/tokens.css` / `base.css`：`:root` / `data-theme` 与文档重置
- `src/styles/naive-portals.css`：`.n-modal-mask` 等无本地根节点、必须挂到 body 的覆盖

页面模块：`files` / `shared` / `cloud` / `login` / `settings` / `transfer` / `app-shell`，以及侧栏/标题栏旁挂 `.module.css`。
