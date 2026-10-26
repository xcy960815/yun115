# 样式约定迁移说明

## 2026-10-26（本轮）：SFC scoped less + 抽出 layout

对齐参考前端 `study-java-vue`：

- `App.vue` 仅 Naive providers + `<router-view />`
- 布局 chrome 在 `src/layouts/AppLayout.vue`，由路由父级挂载
- 页面/组件样式改为 Vue SFC 内 `<style lang="less" scoped>`；跨页 partial 为 `src/styles/*.less`，在 SFC 中 `@import`
- 已移除旁挂 `*.module.css` / CSS Modules 绑定；全局仍仅 `tokens` / `base` / `naive-portals`
- 预处理器选用 **less**（参考项目 SFC 以 less 为主，同时有少量 scss；本仓库统一 less）

详见 [.agents/standards/frontend-page-patterns.md](../../.agents/standards/frontend-page-patterns.md)「样式加载约定」。

## 上一轮（已取代）：CSS Modules

曾取消 `src/styles/index.css` 全局桶，改为 `*.module.css`。该方案已被本轮 SFC scoped less 取代，勿再恢复 Modules 旁挂文件。
