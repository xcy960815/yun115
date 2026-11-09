<script setup lang="ts">
import ListEmptyState from '../../components/ListEmptyState/index.vue'
</script>

<template>
  <div class="files-page">
    <header class="files-title-row">
      <h1>分享</h1>
      <span class="files-title-caption">开放平台无分享端点，本页保持占位</span>
    </header>
    <ListEmptyState variant="share" title="暂不支持分享" class="share-empty">
      官方 `/open/` 已核实清单仅含 auth、folder、ufile、upload、rb、offline、user、video，不含
      list/create/cancel 分享接口；参考客户端亦自述分享依赖 Cookie。产品边界禁止 Cookie
      API，故不接入 IPC 与假操作入口。详见 docs/temporary/current-status.md。
    </ListEmptyState>
  </div>
</template>

<style lang="less" scoped>
@import './share.less';
</style>
