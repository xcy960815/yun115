<script setup lang="ts">
import ListEmptyState from '../components/ListEmptyState.vue'
import filesStyles from '../styles/files.module.css'
</script>

<template>
  <div :class="filesStyles['files-page']">
    <header :class="filesStyles['files-title-row']">
      <h1>分享</h1>
      <span :class="filesStyles['files-title-caption']">当前版本尚未接入分享功能</span>
    </header>
    <ListEmptyState variant="share" title="暂不支持分享" :class="filesStyles['share-empty']">
      开放平台分享能力就绪前，本页仅作占位，不提供假操作入口。
    </ListEmptyState>
  </div>
</template>
