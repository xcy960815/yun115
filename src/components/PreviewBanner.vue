<script setup lang="ts">
import { NButton } from 'naive-ui'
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
      <n-button v-if="!configured" secondary size="small" @click="goSetup">返回设置</n-button>
      <n-button type="primary" size="small" @click="goSettings">
        {{ configured ? '去设置' : '填写 app_id' }}
      </n-button>
    </div>
  </aside>
</template>
