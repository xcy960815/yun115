<script setup lang="ts">
import {
  NButton,
  NCheckbox,
  NDrawer,
  NDrawerContent,
  NDropdown,
  NInput,
  NSelect,
  NSpin
} from 'naive-ui'
import ListEmptyState from '../components/ListEmptyState.vue'
import VideoPlayerModal from '../components/VideoPlayerModal.vue'
import { useFilesPage } from '../composables/useFilesPage'
import filesStyles from '../styles/files.module.css'
import sharedStyles from '../styles/shared.module.css'

const {
  activateFile,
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
  downloadableSelected,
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
  toggleStarFlow,
  typeLabel,
  uploadLocalFiles,
  uploadRunning,
  uploadStartError,
  writeError,
  writing
} = useFilesPage()
</script>

<template>
  <main
    :class="[filesStyles['files-page'], dropActive ? filesStyles['is-drop-target'] : undefined]"
  >
    <div v-if="dropActive" aria-live="polite" :class="sharedStyles['drop-overlay']">
      松开以上传到当前目录（文件夹将递归展开为文件）
    </div>

    <header :class="filesStyles['files-title-row']">
      <h1>{{ currentFolderName }}</h1>
    </header>

    <section aria-label="文件操作" :class="filesStyles['files-actions']">
      <button
        type="button"
        :disabled="writing || filesLoading || uploadRunning"
        @click="uploadLocalFiles"
        :class="filesStyles['files-action']"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M12 16V5m0 0-4 4m4-4 4 4M5 19h14"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        {{ uploadRunning ? '加入上传…' : '上传文件' }}
      </button>
      <button
        type="button"
        :disabled="writing || filesLoading"
        @click="openNewFolderForm"
        :class="filesStyles['files-action']"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M3 7.2A1.7 1.7 0 0 1 4.7 5.5h4l2 2.2h8.6A1.7 1.7 0 0 1 21 9.4v8a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 17.4V7.2Z"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linejoin="round"
          />
          <path
            d="M12 11v5m-2.5-2.5h5"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
          />
        </svg>
        新建文件夹
      </button>

      <span :class="filesStyles['files-action-divider']" />

      <button
        type="button"
        :disabled="
          batchRunning || planningFolderId !== null || writing || downloadableSelected.length === 0
        "
        @click="startBatchDownloadFlow"
        :class="filesStyles['files-action']"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M12 5v11m0 0 4-4m-4 4-4-4M5 19h14"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        {{ batchRunning ? '正在加入…' : '下载所选…' }}
      </button>
      <button
        type="button"
        :disabled="writing || selectedItems.length === 0 || searchActive"
        @click="beginTransfer('move')"
        :class="filesStyles['files-action']"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="m9 5-4 4 4 4M5 9h10m-4 6 4 4 4-4m-4 4V9"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        移动…
      </button>
      <button
        type="button"
        :disabled="writing || selectedItems.length === 0 || searchActive"
        @click="beginTransfer('copy')"
        :class="filesStyles['files-action']"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <rect
            x="8.5"
            y="8.5"
            width="11"
            height="11"
            rx="1.6"
            stroke="currentColor"
            stroke-width="1.7"
          />
          <path
            d="M15.5 5.5v-.4A1.6 1.6 0 0 0 13.9 3.5H5.6A1.6 1.6 0 0 0 4 5.1v8.3a1.6 1.6 0 0 0 1.6 1.6h.4"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
          />
        </svg>
        复制…
      </button>
      <button
        type="button"
        :disabled="writing || selectedItems.length === 0 || searchActive"
        @click="requestDeleteSelected"
        :class="filesStyles['files-action']"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        删除…
      </button>
    </section>

    <div :class="filesStyles['files-crumbs-row']">
      <div :class="filesStyles['files-crumbs']">
        <button
          type="button"
          title="全部文件"
          @click="goRoot"
          :class="filesStyles['files-crumbs-root']"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M4 10.5 12 4l8 6.5V20a1 1 0 0 1-1 1h-5v-6H10v6H5a1 1 0 0 1-1-1v-9.5Z"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linejoin="round"
            />
          </svg>
        </button>
        <template v-if="!searchActive">
          <template v-for="(item, index) in path" :key="item.id">
            <span v-if="index > 0" :class="filesStyles['files-crumb-sep']">/</span>
            <a
              v-if="index < path.length - 1"
              href="#"
              @click.prevent="goToPath(item)"
              :class="filesStyles['files-crumb-link']"
              >{{ item.name }}</a
            >
            <span v-else :class="filesStyles['files-crumb-current']">{{ item.name }}</span>
          </template>
        </template>
        <span v-else :class="filesStyles['files-crumb-current']">搜索结果</span>
      </div>
      <div :class="filesStyles['files-action-search']">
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
      <div :class="filesStyles['files-crumbs-tools']">
        <n-select
          v-if="!searchActive"
          v-model:value="order"
          :options="orderOptions"
          size="small"
          style="width: 104px"
          @update:value="reloadFirstPage"
        />
        <button
          v-if="!searchActive"
          type="button"
          :title="ascending ? '当前升序，点击切换为降序' : '当前降序，点击切换为升序'"
          @click="toggleOrder"
          :class="[filesStyles['files-tool-btn'], filesStyles['is-icon']]"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M8 5v14m0 0-3-3m3 3 3-3M16 19V5m0 0-3 3m3-3 3 3"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
        <n-select
          v-model:value="filter"
          :options="filterOptions"
          size="small"
          style="width: 92px"
          @update:value="reloadFirstPage"
        />
        <button
          type="button"
          :disabled="!canGoUp || filesLoading"
          title="上一级"
          @click="goUp"
          :class="[filesStyles['files-tool-btn'], filesStyles['is-icon']]"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="m14 6-6 6 6 6"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
      </div>
    </div>

    <section v-if="newFolderOpen" aria-label="新建文件夹" :class="sharedStyles['inline-form-bar']">
      <label>
        <span>文件夹名称</span>
        <n-input
          v-model:value="newFolderName"
          maxlength="255"
          autocomplete="off"
          spellcheck="false"
          :disabled="writing"
          @keydown.enter.prevent="submitNewFolder"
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
      :class="[sharedStyles['batch-bar'], sharedStyles['batch-bar--transfer']]"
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

    <p v-if="writeError" :class="sharedStyles['error-banner']">{{ writeError.message }}</p>
    <p v-if="filesError" :class="sharedStyles['error-banner']">
      {{ filesError.message }}
      <n-button text type="primary" @click="reloadFirstPage">重试</n-button>
    </p>
    <p v-if="uploadStartError" :class="sharedStyles['error-banner']">
      {{ uploadStartError.message }}
    </p>

    <section :class="filesStyles['files-table-wrap']">
      <button
        type="button"
        :disabled="filesLoading"
        title="刷新"
        @click="reloadFirstPage"
        :class="filesStyles['files-fab']"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M19 12a7 7 0 1 1-2.05-4.95M19 4v3.5h-3.5"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>

      <n-spin :show="filesLoading">
        <div
          v-if="files.length"
          @contextmenu="onEmptyContextMenu"
          :class="filesStyles['files-table-scroll']"
        >
          <table :class="filesStyles['files-table']">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th style="width: 110px" :class="filesStyles['files-cell-center']">大小</th>
                <th style="width: 92px" :class="filesStyles['files-cell-center']">类型</th>
                <th style="width: 150px" :class="filesStyles['files-cell-center']">修改时间</th>
                <th style="width: 96px">操作</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="file in files"
                :key="file.id"
                @click="activateFile(file)"
                @contextmenu="onRowContextMenu($event, file)"
                :class="[rowChecked(file) ? filesStyles['is-selected'] : undefined]"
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
                  <span :class="filesStyles['files-name-cell']">
                    <svg
                      v-if="file.isDirectory"
                      viewBox="0 0 24 24"
                      aria-hidden="true"
                      :class="filesStyles['files-folder-icon']"
                    >
                      <path
                        d="M3 6.9c0-.9.7-1.6 1.6-1.6h4.2c.5 0 1 .23 1.3.63l1 1.27h8.3c.9 0 1.6.7 1.6 1.6v1.3H3V6.9Z"
                        fill="#f0a53a"
                      />
                      <path
                        d="M3 9.8h18v7.6c0 .9-.7 1.6-1.6 1.6H4.6c-.9 0-1.6-.7-1.6-1.6V9.8Z"
                        fill="#ffcd4d"
                      />
                    </svg>
                    <svg
                      v-else-if="file.isVideo"
                      viewBox="0 0 24 24"
                      fill="none"
                      aria-hidden="true"
                      :class="filesStyles['files-file-icon']"
                    >
                      <path
                        d="M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linejoin="round"
                      />
                      <path d="M13.5 3.5V8H18" stroke="currentColor" stroke-width="1.6" />
                      <path d="M10.2 10.6v4.8l4.3-2.4-4.3-2.4Z" fill="currentColor" />
                    </svg>
                    <svg
                      v-else
                      viewBox="0 0 24 24"
                      fill="none"
                      aria-hidden="true"
                      :class="filesStyles['files-file-icon']"
                    >
                      <path
                        d="M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linejoin="round"
                      />
                      <path d="M13.5 3.5V8H18" stroke="currentColor" stroke-width="1.6" />
                    </svg>
                    <span :title="file.name" :class="filesStyles['item-name']">{{
                      file.name
                    }}</span>
                    <span v-if="file.starred" title="已星标" :class="filesStyles['files-star']"
                      >★</span
                    >
                  </span>
                </td>
                <td :class="[filesStyles['files-cell-center'], filesStyles['files-cell-num']]">
                  {{ formatSize(file) }}
                </td>
                <td :class="[filesStyles['files-cell-center'], filesStyles['files-cell-muted']]">
                  {{ typeLabel(file) }}
                </td>
                <td
                  :class="[
                    filesStyles['files-cell-center'],
                    filesStyles['files-cell-muted'],
                    filesStyles['files-cell-num']
                  ]"
                >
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
        <div v-else-if="filesLoading" :class="filesStyles['spin-placeholder']" />
        <ListEmptyState
          v-else
          variant="folder"
          :title="!authenticated ? '未登录' : searchActive ? '没有匹配结果' : '此目录为空'"
          @contextmenu="onEmptyContextMenu"
        >
          <template v-if="!authenticated">登录后可查看云盘文件。</template>
          <template v-else-if="searchActive">试试其他关键词，或切换「仅当前目录」。</template>
          <template v-else>没有文件或子文件夹。</template>
        </ListEmptyState>
      </n-spin>

      <footer :class="filesStyles['files-bottom-bar']">
        <button
          type="button"
          :disabled="filesLoading || files.length === 0"
          @click="selectAllPage"
          :class="filesStyles['files-link-btn']"
        >
          全选
        </button>
        <button
          type="button"
          :disabled="filesLoading || files.length === 0"
          @click="invertSelection"
          :class="filesStyles['files-link-btn']"
        >
          反选
        </button>
        <span :class="filesStyles['files-count']">{{ bottomSummary }}</span>
        <button
          v-if="selectedItems.length > 0"
          type="button"
          :disabled="filesLoading"
          @click="clearFileSelection"
          :class="filesStyles['files-link-btn']"
        >
          清除
        </button>
        <div :class="filesStyles['files-bottom-right']">
          <button
            type="button"
            :disabled="offset === 0 || filesLoading"
            title="上一页"
            @click="loadFiles(Math.max(0, offset - pageSize))"
            :class="filesStyles['page-step']"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m14 6-6 6 6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
          <button
            type="button"
            :disabled="!hasMore || filesLoading"
            title="下一页"
            @click="loadFiles(offset + pageSize)"
            :class="filesStyles['page-step']"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m10 6 6 6-6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
          <span :class="filesStyles['files-page-size']">
            每页显示
            <n-select
              v-model:value="pageSize"
              :options="pageSizeOptions"
              size="small"
              style="width: 78px"
              @update:value="reloadFirstPage"
            />
          </span>
        </div>
      </footer>
    </section>

    <n-drawer v-model:show="detailOpen" :width="340" placement="right">
      <n-drawer-content closable :title="selected?.name || '文件详情'">
        <template v-if="selected">
          <p :class="sharedStyles['eyebrow']">文件详情</p>
          <dl :class="sharedStyles['detail-list']">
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
          </dl>
          <p v-if="detailLoading" :class="sharedStyles['hint']">正在核对官方详情…</p>
          <p v-else-if="detailError" :class="sharedStyles['error-banner']">
            {{ detailError.message }}
          </p>
          <p v-else-if="detail" :class="sharedStyles['hint']">官方详情接口已返回该文件。</p>
          <form @submit.prevent="submitRename" :class="sharedStyles['inline-form']">
            <label>
              <span>重命名</span>
              <n-input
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
              :disabled="writing || searchActive || renameDraft.trim() === selected.name"
            >
              保存名称
            </n-button>
          </form>
          <div :class="sharedStyles['detail-actions']">
            <n-button
              secondary
              size="small"
              :disabled="writing || searchActive"
              @click="toggleStarFlow"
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
              {{ savingPath ? '选择保存位置…' : '下载到…' }}
            </n-button>
            <n-button
              secondary
              size="small"
              v-if="!searchActive"
              :disabled="writing"
              @click="requestDeleteCurrent"
            >
              删除…
            </n-button>
          </div>
          <p v-if="downloadStartError" :class="sharedStyles['error-banner']">
            {{ downloadStartError.message }}
          </p>
        </template>
      </n-drawer-content>
    </n-drawer>

    <section
      v-if="mutationNotice"
      aria-label="写操作结果"
      :class="[sharedStyles['panel'], sharedStyles['batch-panel']]"
    >
      <header :class="sharedStyles['download-head']">
        <p :class="sharedStyles['eyebrow']">{{ mutationNotice.title }}结果</p>
        <n-button text type="primary" @click="closeMutationNotice">关闭</n-button>
      </header>
      <p :class="[sharedStyles['muted'], sharedStyles['batch-summary']]">
        成功 {{ mutationNotice.succeeded }} 项<template v-if="mutationNotice.failures.length"
          >，失败 {{ mutationNotice.failures.length }} 项</template
        ><template v-if="mutationNotice.unverified"
          >，待核对 {{ mutationNotice.unverified }} 项</template
        >。
      </p>
      <p v-if="mutationNotice.note" :class="sharedStyles['hint']">{{ mutationNotice.note }}</p>
      <ul v-if="mutationNotice.failures.length" :class="sharedStyles['batch-failure-list']">
        <li v-for="(failure, index) in mutationNotice.failures" :key="`${failure.name}-${index}`">
          <span :class="sharedStyles['batch-failure-name']">{{ failure.name }}</span>
          <span :class="sharedStyles['muted']">{{ failure.message }}</span>
        </li>
      </ul>
    </section>

    <section
      v-if="batchNotice || batchError"
      aria-label="批量下载结果"
      :class="[sharedStyles['panel'], sharedStyles['batch-panel']]"
    >
      <header :class="sharedStyles['download-head']">
        <p :class="sharedStyles['eyebrow']">批量下载</p>
        <n-button text type="primary" @click="closeBatchNotice">关闭</n-button>
      </header>
      <p v-if="batchError" :class="sharedStyles['error-banner']">{{ batchError.message }}</p>
      <template v-if="batchNotice">
        <p :class="[sharedStyles['muted'], sharedStyles['batch-summary']]">
          已加入 {{ batchNotice.added }} 个下载任务<template v-if="batchNotice.failures.length"
            >，{{ batchNotice.failures.length }} 个未加入</template
          >。
        </p>
        <p v-if="batchNotice.note" :class="sharedStyles['muted']">{{ batchNotice.note }}</p>
        <p v-if="batchNotice.truncated" :class="sharedStyles['hint']">
          文件夹内文件超过 500 个，本次仅加入前 500 个。
        </p>
        <ul v-if="batchNotice.failures.length" :class="sharedStyles['batch-failure-list']">
          <li v-for="(failure, index) in batchNotice.failures" :key="`${failure.name}-${index}`">
            <span :class="sharedStyles['batch-failure-name']">{{ failure.name }}</span>
            <span :class="sharedStyles['muted']">{{ failure.message }}</span>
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
      @select="onCtxMenuSelect"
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
