# 页面与样式工作

功能开发正在推进，样式对齐是并行工作线。开始前看目标页面及工作区差异，明确本轮负责的一个页面/组件与验收状态。

- 使用现有 Vue 3、Naive UI 与主题体系；旧归档中的“禁止组件库”不再适用。优先查 `src/App.vue`、`src/ui/naive.ts`、`src/styles/` 与同类页面，再新增样式。
- 样式任务保留事件、表单语义、数据绑定、路由、IPC 与业务校验。若需要改变行为，说明原因并判断是否属于当前授权范围。
- 跨页面统一间距、字号、颜色、表格密度、弹窗、按钮和状态表达；“所有页面一致”指共用视觉语言，页面结构按各自用途对齐，不套成相同布局。
- 先复用主题变量和组件 overrides；全局选择器检查所有消费方，局部样式尽量限制作用域。禁止为匹配一张截图破坏深浅色、滚动或长文本。
- 空态、未登录、加载、错误、选中、禁用、弹窗都属于页面验收；不能只对齐有数据的静态首页。
- 未配置 app_id 仍可导航；不恢复设置拦截、预览模式开关或催促配置的横幅。前端开发样例必须与真实 Tauri 运行隔离，不能伪造业务成功。

## 样式加载约定（CSS Modules / scoped）

- 全局只保留令牌与重置：`src/styles/global.css`（`tokens.css` + `base.css` + `naive-portals.css`）由 `main.ts` 引入一次。禁止再恢复把各页 CSS 打进 `styles/index.css` 桶文件的做法。
- 页面/组件样式用 Vue 侧导入：
  - 页面级 BEM 类：`import styles from './xxx.module.css'`，模板用 `:class="styles['foo']"`（CSS Modules）。
  - 跨页列表壳：`files.module.css` / `shared.module.css`，在用到的 SFC 里按需 import，不全局注入。
  - 壳层：`app-shell.module.css`、`AppSidebar.module.css`、`AppTitlebar.module.css`。
  - 极小的组件局部微调：`<style scoped>`（如 `VideoPlayerModal.vue`）。
- Naive UI 会 teleport 到 `body` 的节点：本地 class 仍走 Modules；选择器里的 `.n-*` 用 `:global(.n-xxx)`。纯遮罩等无本地根节点的规则放在 `naive-portals.css`（保持全局），避免深色弹层/目录选择器样式丢失。
- 不引入 Tailwind/SCSS；Vite 原生 CSS Modules 足够。

对照参考应用时先选一页，记录窗口尺寸/缩放、主题、状态及证据；同条件截图后再调整。样式相似度是观察结论，不使用未经测量的“100% 还原”。复现视觉结构时使用自有实现，不复制专有代码、图标、资源或整段文案。

验证按 [验证规则](../core/verification.md) 执行。浏览器样例能辅助布局，但不证明原生窗口、登录、视频或云端业务可用。

## 样式线已建立的框架资产（2026-10-25，样式对齐工作线）

对照 115-Desktop 1.5.6 采样建立；主页、回收站、云下载三页已接入。后续页面对齐时优先复用以下资产，不再各页新写：

- 令牌在 `src/styles/tokens.css`：`--accent: #007aff`、`--page: #f7f9fc`、`--sidebar-bg: #f0f4f9`、`--panel-border: #e8eaed`、`--inset: #f2f4f7`（行悬停/选中底）；深色页 `#202831`、侧栏/标题栏 `#19212a`、面板 `#2b333c`、强调 `#298fff`（2026-10-26 窗口截图复核）。
- 窄侧边栏是手写组件 `src/components/AppSidebar.vue`（73px、图标上文字下、激活白卡片+左蓝条），NMenu 已弃用；导航/外观/登录行为挂在同一 composable 上。
- 列表页表格用 `.files-table` 手写体系（44px 行高、34px sticky 表头、圆角方形复选框），NDataTable 已从主页/回收站/云下载移除；替换时保留原列渲染逻辑、事件与行点击。
- 页头 `.files-title-row`（26px 标题+可选灰色说明+右侧 `.files-crumbs-tools`）、操作行 `.files-actions`（白面板）与 `--plain` 变体（无底色，云下载用）、底栏 `.files-bottom-bar`（全选/反选/计数/翻页）、悬浮刷新 `.files-fab`。
- 全选/反选/清除是对既有选中 Set 的纯前端操作，不新增 IPC。
- 列表空态共用 `ListEmptyState.vue`（大描边图标 + 标题 + 说明），主页/回收站/分享/云下载/传输一致；勿再引入 NEmpty 作为列表空态。

## 开发预览桩

`src/utils/devPreview.ts` 仅在 `import.meta.env.DEV` 且无 Tauri 环境时注入 `window.__TAURI_INTERNALS__`（生产构建静态移除）。约定：列表/配额类只读命令返回合成样例；一切写命令显式 reject `PREVIEW_ONLY`；新页面对齐时在此补对应 `list_*` mock。注意 IPC 参数可能包裹在 `{ query }` / `{ request }` 内，以 `src/api/` 实际 invoke 形状为准。

验证流程：`pnpm typecheck`、`pnpm build`，再在浏览器（1000×700 视口）打开 `pnpm tauri dev` 的 vite 端口对照截图；`__TAURI_INTERNALS__` 缺失时的报错属预期，不是页面 bug。

- 列表页右键菜单共用 `src/composables/useContextMenu.ts`（坐标、`show`、空白处打开、行内保选区）；页面只保留选项与动作。
