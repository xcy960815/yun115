<script setup lang="ts">
import { useRouter } from 'vue-router'
import { useSession } from '../composables/useSession'

const router = useRouter()
const { previewMode, authenticated, configured } = useSession()

function goSettings() {
  void router.push({ name: 'settings' })
}

function goSetup() {
  void router.push({ name: 'setup' })
}
</script>

<template>
  <aside v-if="previewMode && !authenticated" class="preview-banner" role="status">
    <div>
      <strong>界面预览</strong>
      <span class="muted">
        当前为空态示意，未登录、未调用 115。可点左侧菜单预览各页布局；读写与下载等操作需
        {{ configured ? '先登录' : '先填写 app_id 并登录' }}。
      </span>
    </div>
    <div class="preview-banner-actions">
      <button
        v-if="!configured"
        type="button"
        class="button button--ghost button--small"
        @click="goSetup"
      >
        返回设置
      </button>
      <button type="button" class="button button--small" @click="goSettings">
        {{ configured ? '去设置' : '填写 app_id' }}
      </button>
    </div>
  </aside>
</template>
