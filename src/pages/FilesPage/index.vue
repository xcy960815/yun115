<script setup lang="ts">
import {
  NButton,
  NCheckbox,
  NDrawer,
  NDrawerContent,
  NDropdown,
  NInput,
  NSelect,
  NSpin,
  type InputInst
} from 'naive-ui'
import { nextTick, ref, watch } from 'vue'
import AppIcon from '../../components/AppIcon.vue'
import ListBottomBar from '../../components/ListBottomBar.vue'
import ListEmptyState from '../../components/ListEmptyState/index.vue'
import MutationNoticePanel from '../../components/MutationNoticePanel.vue'
import VideoPlayerModal from '../../components/VideoPlayerModal/index.vue'
import { useFilesPage } from '../../composables/useFilesPage'

const renameInputRef = ref<InputInst | null>(null)
const newFolderInputRef = ref<InputInst | null>(null)

const {
  activateFile,
  analyzeSpeedFlow,
  analyzingSpeed,
  ascending,
  authenticated,
  batchError,
  batchNotice,
  batchRunning,
  beginTransfer,
  bottomSummary,
  canGoUp,
  cancelTransfer,
  clearFileSelection,
  clearSearch,
  closeBatchNotice,
  closeMutationNotice,
  commitTransferHere,
  ctxMenuOptions,
  ctxMenuShow,
  ctxMenuX,
  ctxMenuY,
  currentFolderName,
  detail,
  detailError,
  detailLoading,
  detailOpen,
  downloadStartError,
  dropActive,
  files,
  filesError,
  filesLoading,
  filter,
  filterOptions,
  formatDate,
  formatSize,
  goRoot,
  goToPath,
  goUp,
  hasMore,
  invertSelection,
  loadFiles,
  mutationNotice,
  newFolderName,
  newFolderOpen,
  offset,
  onCtxMenuSelect,
  onCtxMenuShowUpdate,
  onEmptyContextMenu,
  onRowContextMenu,
  openNewFolderForm,
  order,
  orderOptions,
  pageSize,
  pageSizeOptions,
  path,
  pendingTransfer,
  planningFolderId,
  playingFile,
  reloadFirstPage,
  retryFiles,
  renameDraft,
  requestDeleteCurrent,
  requestDeleteSelected,
  rowChecked,
  savingPath,
  searchActive,
  searchInCurrentFolder,
  searchInput,
  selectAllPage,
  selected,
  selectedItems,
  startBatchDownloadFlow,
  startDownloadFlow,
  startFolderDownloadFlow,
  submitNewFolder,
  submitRename,
  submitSearch,
  toggleOrder,
  toggleSelected,
  toggleStarFile,
  typeLabel,
  uploadLocalFiles,
  uploadLocalFolders,
  uploadRunning,
  uploadStartError,
  writeError,
  writing
} = useFilesPage()

watch(newFolderOpen, (open) => {
  if (open) void nextTick(() => newFolderInputRef.value?.focus())
})

function onRenameCtxSelect(key: string | number) {
  onCtxMenuSelect(key)
  if (String(key) === 'rename') void nextTick(() => renameInputRef.value?.focus())
}
</script>

<template>
  <main :class="['files-page', dropActive ? 'is-drop-target' : undefined]">
    <div v-if="dropActive" aria-live="polite" class="drop-overlay">
      松开以上传到当前目录（文件夹将递归展开为文件）
    </div>

    <header class="files-title-row">
      <h1>{{ currentFolderName }}</h1>
    </header>

    <section aria-label="文件操作" class="files-actions">
      <button
        type="button"
        :disabled="writing || filesLoading || searchActive || !authenticated || uploadRunning"
        @click="uploadLocalFiles"
        class="files-action"
      >
        <AppIcon name="upload" />
        {{ uploadRunning ? '加入上传…' : '上传文件' }}
      </button>
      <button
        type="button"
        :disabled="writing || filesLoading || searchActive || !authenticated || uploadRunning"
        @click="uploadLocalFolders"
        class="files-action"
      >
        <AppIcon name="folder-upload" />
        上传文件夹
      </button>
      <button
        type="button"
        :disabled="writing || filesLoading || searchActive || !authenticated"
        @click="openNewFolderForm"
        class="files-action"
      >
        <AppIcon name="folder-plus" />
        新建文件夹
      </button>

      <span class="files-action-divider" />

      <button
        type="button"
        :disabled="
          batchRunning || planningFolderId !== null || writing || selectedItems.length === 0
        "
        @click="startBatchDownloadFlow"
        class="files-action"
      >
        <AppIcon name="download" />
        {{ batchRunning ? '正在加入…' : '下载所选' }}
      </button>
      <button
        type="button"
        :disabled="writing || selectedItems.length === 0 || searchActive"
        @click="beginTransfer('move')"
        class="files-action"
      >
        <AppIcon name="move" />
        移动
      </button>
      <button
        type="button"
        :disabled="writing || selectedItems.length === 0 || searchActive"
        @click="beginTransfer('copy')"
        class="files-action"
      >
        <AppIcon name="copy" />
        复制
      </button>
      <button
        type="button"
        :disabled="writing || selectedItems.length === 0 || searchActive"
        @click="requestDeleteSelected"
        class="files-action"
      >
        <AppIcon name="trash" />
        删除
      </button>
    </section>

    <div class="files-crumbs-row">
      <div class="files-crumbs">
        <button type="button" title="全部文件" @click="goRoot" class="files-crumbs-root">
          <AppIcon name="home" />
        </button>
        <template v-if="!searchActive">
          <template v-for="(item, index) in path" :key="item.id">
            <span v-if="index > 0" class="files-crumb-sep">/</span>
            <a
              v-if="index < path.length - 1"
              href="#"
              @click.prevent="goToPath(item)"
              class="files-crumb-link"
              >{{ item.name }}</a
            >
            <span v-else class="files-crumb-current">{{ item.name }}</span>
          </template>
        </template>
        <span v-else class="files-crumb-current">搜索结果</span>
      </div>
      <div class="files-action-search">
        <n-checkbox
          v-model:checked="searchInCurrentFolder"
          :disabled="filesLoading"
          @update:checked="() => searchActive && reloadFirstPage()"
        >
          仅当前目录
        </n-checkbox>
        <n-input
          v-model:value="searchInput"
          size="small"
          clearable
          autocomplete="off"
          spellcheck="false"
          placeholder="搜索文件…"
          :disabled="filesLoading"
          @clear="clearSearch"
          @keydown.enter.prevent="submitSearch"
        />
        <n-button
          v-if="searchActive"
          text
          type="primary"
          :disabled="filesLoading"
          @click="clearSearch"
        >
          清除
        </n-button>
      </div>
      <div class="files-crumbs-tools">
        <n-select
          v-if="!searchActive"
          v-model:value="order"
          :options="orderOptions"
          size="small"
          style="width: 104px"
          :disabled="filesLoading"
          @update:value="reloadFirstPage"
        />
        <button
          v-if="!searchActive"
          type="button"
          :disabled="filesLoading"
          :title="ascending ? '当前升序，点击切换为降序' : '当前降序，点击切换为升序'"
          @click="toggleOrder"
          :class="['files-tool-btn', 'is-icon']"
        >
          <AppIcon :name="ascending ? 'arrow-up' : 'arrow-down'" />
        </button>
        <n-select
          v-model:value="filter"
          :options="filterOptions"
          size="small"
          style="width: 92px"
          :disabled="filesLoading"
          @update:value="reloadFirstPage"
        />
        <button
          type="button"
          :disabled="!canGoUp || filesLoading"
          title="上一级"
          @click="goUp"
          :class="['files-tool-btn', 'is-icon']"
        >
          <AppIcon name="chevron-left" />
        </button>
      </div>
    </div>

    <section v-if="newFolderOpen" aria-label="新建文件夹" class="inline-form-bar">
      <label>
        <span>文件夹名称</span>
        <n-input
          ref="newFolderInputRef"
          v-model:value="newFolderName"
          maxlength="255"
          autocomplete="off"
          spellcheck="false"
          :disabled="writing"
          @keydown.enter.prevent="submitNewFolder"
          @keydown.esc.prevent="newFolderOpen = false"
        />
      </label>
      <n-button type="primary" size="small" :disabled="writing" @click="submitNewFolder">
        {{ writing ? '创建中…' : '创建' }}
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="newFolderOpen = false">
        取消
      </n-button>
    </section>

    <section
      v-if="pendingTransfer"
      aria-label="选择目标目录"
      :class="['batch-bar', 'batch-bar--transfer']"
    >
      <span
        >正在{{ pendingTransfer.mode === 'move' ? '移动' : '复制' }}
        <strong>{{ pendingTransfer.ids.length }}</strong> 项。导航到目标目录后点「放到这里」。</span
      >
      <n-button
        type="primary"
        size="small"
        :disabled="writing || searchActive"
        @click="commitTransferHere"
      >
        {{ writing ? '处理中…' : '放到这里' }}
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="cancelTransfer"> 取消 </n-button>
    </section>

    <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
    <p v-if="uploadStartError" class="error-banner">
      {{ uploadStartError.message }}
    </p>

    <section class="files-table-wrap">
      <button
        v-if="!filesError"
        type="button"
        :disabled="filesLoading"
        title="刷新"
        @click="reloadFirstPage"
        class="files-fab"
      >
        <AppIcon name="refresh" />
      </button>

      <n-spin :show="filesLoading">
        <div
          v-if="filesError"
          class="files-load-error"
          :class="{ 'has-rows': files.length > 0 }"
          role="status"
        >
          <strong>{{ searchActive ? '搜索结果加载失败' : '文件列表加载失败' }}</strong>
          <span>{{ filesError.message }}</span>
          <n-button size="small" secondary @click="retryFiles">重试</n-button>
        </div>
        <div v-if="files.length" @contextmenu="onEmptyContextMenu" class="files-table-scroll">
          <table class="files-table">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th style="width: 110px" class="files-cell-center">大小</th>
                <th style="width: 92px" class="files-cell-center">类型</th>
                <th style="width: 150px" class="files-cell-center">修改时间</th>
                <th style="width: 96px">操作</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="file in files"
                :key="file.id"
                @click="activateFile(file)"
                @contextmenu="onRowContextMenu($event, file)"
                :class="[rowChecked(file) ? 'is-selected' : undefined]"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(file)"
                    :disabled="filesLoading"
                    @update:checked="() => toggleSelected(file)"
                  />
                </td>
                <td>
                  <span class="files-name-cell">
                    <AppIcon
                      :name="
                        file.isDirectory ? 'folder-filled' : file.isVideo ? 'file-video' : 'file'
                      "
                      :class="file.isDirectory ? 'files-folder-icon' : 'files-file-icon'"
                    />
                    <span :title="file.name" class="item-name">{{ file.name }}</span>
                    <span v-if="file.starred" title="已星标" class="files-star">★</span>
                  </span>
                </td>
                <td :class="['files-cell-center', 'files-cell-num']">
                  {{ formatSize(file) }}
                </td>
                <td :class="['files-cell-center', 'files-cell-muted']">
                  {{ typeLabel(file) }}
                </td>
                <td :class="['files-cell-center', 'files-cell-muted', 'files-cell-num']">
                  {{ formatDate(file.modifiedAt) }}
                </td>
                <td>
                  <n-button
                    v-if="file.isVideo && !file.isDirectory"
                    text
                    type="primary"
                    size="tiny"
                    :disabled="playingFile !== null"
                    @click.stop="playingFile = file"
                  >
                    播放
                  </n-button>
                  <n-button
                    v-else-if="file.isDirectory"
                    text
                    type="primary"
                    size="tiny"
                    :disabled="planningFolderId !== null || batchRunning"
                    @click.stop="startFolderDownloadFlow(file)"
                  >
                    {{ planningFolderId === file.id ? '分析中…' : '递归下载' }}
                  </n-button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else-if="filesLoading" class="spin-placeholder" />
        <ListEmptyState
          v-else-if="!filesError"
          variant="folder"
          :title="!authenticated ? '未登录' : searchActive ? '没有匹配结果' : '此目录为空'"
          @contextmenu="onEmptyContextMenu"
        >
          <template v-if="!authenticated">登录后可查看云盘文件。</template>
          <template v-else-if="searchActive">试试其他关键词，或切换「仅当前目录」。</template>
          <template v-else>没有文件或子文件夹。</template>
        </ListEmptyState>
      </n-spin>

      <ListBottomBar
        v-if="files.length || (!filesError && !filesLoading)"
        :select-disabled="filesLoading || files.length === 0"
        :summary="bottomSummary"
        :show-clear="selectedItems.length > 0"
        :clear-disabled="filesLoading"
        :prev-disabled="offset === 0 || filesLoading"
        :next-disabled="!hasMore || filesLoading"
        @select-all="selectAllPage"
        @invert="invertSelection"
        @clear="clearFileSelection"
        @prev="loadFiles(Math.max(0, offset - pageSize))"
        @next="loadFiles(offset + pageSize)"
      >
        <span class="files-page-size">
          每页显示
          <n-select
            v-model:value="pageSize"
            :options="pageSizeOptions"
            size="small"
            style="width: 78px"
            @update:value="reloadFirstPage"
          />
        </span>
      </ListBottomBar>
    </section>

    <n-drawer v-model:show="detailOpen" :width="340" placement="right">
      <n-drawer-content closable :title="selected?.name || '文件详情'">
        <template v-if="selected">
          <p class="eyebrow">文件详情</p>
          <dl class="detail-list">
            <div>
              <dt>类型</dt>
              <dd>{{ typeLabel(selected) }}</dd>
            </div>
            <div>
              <dt>大小</dt>
              <dd>{{ formatSize(selected) }}</dd>
            </div>
            <div>
              <dt>修改时间</dt>
              <dd>{{ formatDate(selected.modifiedAt) }}</dd>
            </div>
            <div>
              <dt>星标</dt>
              <dd>{{ selected.starred ? '已星标' : '未星标' }}</dd>
            </div>
            <div>
              <dt>文件 ID</dt>
              <dd class="detail-id-row">
                <span class="detail-id">{{ selected.id }}</span>
                <n-button
                  v-if="!selected.isDirectory"
                  secondary
                  size="tiny"
                  :loading="analyzingSpeed"
                  :disabled="writing || analyzingSpeed"
                  @click="analyzeSpeedFlow"
                >
                  分析下载速度
                </n-button>
              </dd>
            </div>
          </dl>
          <p v-if="detailLoading" class="hint">正在核对官方详情…</p>
          <p v-else-if="detailError" class="error-banner">
            {{ detailError.message }}
          </p>
          <p v-else-if="detail" class="hint">官方详情接口已返回该文件。</p>
          <form @submit.prevent="submitRename" class="inline-form">
            <label>
              <span>重命名</span>
              <n-input
                ref="renameInputRef"
                v-model:value="renameDraft"
                maxlength="255"
                autocomplete="off"
                spellcheck="false"
                :disabled="writing || searchActive"
              />
            </label>
            <n-button
              secondary
              size="small"
              attr-type="submit"
              :disabled="
                writing ||
                searchActive ||
                !renameDraft.trim() ||
                renameDraft.trim() === selected.name
              "
            >
              保存名称
            </n-button>
          </form>
          <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
          <div class="detail-actions">
            <n-button
              secondary
              size="small"
              :disabled="writing || searchActive"
              @click="toggleStarFile(selected)"
            >
              {{ selected.starred ? '取消星标' : '加星标' }}
            </n-button>
            <n-button
              secondary
              size="small"
              v-if="!selected.isDirectory"
              :disabled="savingPath"
              @click="startDownloadFlow(selected)"
            >
              {{ savingPath ? '选择保存位置…' : '下载到' }}
            </n-button>
            <n-button
              secondary
              size="small"
              v-if="!searchActive"
              :disabled="writing"
              @click="requestDeleteCurrent"
            >
              删除
            </n-button>
          </div>
          <p v-if="downloadStartError" class="error-banner">
            {{ downloadStartError.message }}
          </p>
        </template>
      </n-drawer-content>
    </n-drawer>

    <MutationNoticePanel
      v-if="mutationNotice"
      :notice="mutationNotice"
      @close="closeMutationNotice"
    />

    <section
      v-if="batchNotice || batchError"
      aria-label="批量下载结果"
      :class="['panel', 'batch-panel']"
    >
      <header class="download-head">
        <p class="eyebrow">{{ batchNotice?.kind === 'upload' ? '批量上传' : '批量下载' }}</p>
        <n-button text type="primary" @click="closeBatchNotice">关闭</n-button>
      </header>
      <p v-if="batchError" class="error-banner">{{ batchError.message }}</p>
      <template v-if="batchNotice">
        <p :class="['muted', 'batch-summary']">
          已加入 {{ batchNotice.added }} 个{{
            batchNotice.kind === 'upload' ? '上传任务' : '下载任务'
          }}<template v-if="batchNotice.failures.length"
            >，{{ batchNotice.failures.length }} 个未加入</template
          >。
        </p>
        <p v-if="batchNotice.note" class="muted">{{ batchNotice.note }}</p>
        <p v-if="batchNotice.kind === 'download' && batchNotice.truncated" class="hint">
          文件夹内文件超过 500 个，本次仅加入前 500 个。
        </p>
        <ul v-if="batchNotice.failures.length" class="batch-failure-list">
          <li v-for="(failure, index) in batchNotice.failures" :key="`${failure.name}-${index}`">
            <span class="batch-failure-name">{{ failure.name }}</span>
            <span class="muted">{{ failure.message }}</span>
          </li>
        </ul>
      </template>
    </section>

    <n-dropdown
      placement="bottom-start"
      trigger="manual"
      :x="ctxMenuX"
      :y="ctxMenuY"
      :show="ctxMenuShow"
      :options="ctxMenuOptions"
      @select="onRenameCtxSelect"
      @update:show="onCtxMenuShowUpdate"
    />

    <VideoPlayerModal
      v-if="playingFile"
      :file-id="playingFile.id"
      :file-name="playingFile.name"
      @close="playingFile = null"
    />
  </main>
</template>

<style lang="less" scoped>
@import './files-page.less';
</style>
