<script setup lang="ts">
import { NEmpty } from 'naive-ui'
</script>

<template>
  <main class="browser-view">
    <section class="browser-header">
      <div>
        <p class="eyebrow">分享</p>
        <h2>我的分享</h2>
      </div>
    </section>

    <section class="panel file-panel">
      <n-empty class="panel-empty">
        <template #default>
          <strong>暂不支持分享</strong>
          <p class="muted empty-desc">当前版本尚未接入分享功能。</p>
        </template>
      </n-empty>
    </section>
  </main>
</template>
