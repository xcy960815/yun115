<script setup lang="ts">
import { NButton, NCheckbox, NDropdown, NSelect, NSpin } from 'naive-ui'
import ListEmptyState from '../components/ListEmptyState.vue'
import { useRecyclePage } from '../composables/useRecyclePage'
import filesStyles from '../styles/files.module.css'
import sharedStyles from '../styles/shared.module.css'

const {
  loadRecycle,
  requestRestoreSelected,
  requestRestoreAll,
  requestPurgeSelected,
  jumpToParent,
  parentLabel,
  requestEmptyRecycle,
  onRowContextMenu,
  onCtxMenuSelect,
  authenticated,
  writeError,
  mutationNotice,
  closeMutationNotice,
  ctxMenuShow,
  ctxMenuX,
  ctxMenuY,
  onCtxMenuShowUpdate,
  onEmptyContextMenu,
  recycleSelectedItems,
  rowChecked,
  toggleSelected,
  selectAllPage,
  invertSelection,
  clearSelection,
  recycleItems,
  recycleCount,
  recycleOffset,
  recyclePageSize,
  recycleHasMore,
  recyclePasswordProtected,
  recycleLoading,
  recycleError,
  writing,
  recyclePageSizeOptions,
  recycleRangeLabel,
  ctxMenuOptions,
  formatBytes,
  formatDate
} = useRecyclePage()
</script>

<template>
  <main :class="filesStyles['files-page']">
    <header :class="filesStyles['files-title-row']">
      <h1>回收站</h1>
      <span :class="filesStyles['files-title-caption']">文件保留15天后删除</span>
      <div :class="filesStyles['files-crumbs-tools']">
        <button
          type="button"
          :disabled="recycleLoading"
          title="刷新"
          @click="loadRecycle(0)"
          :class="[filesStyles['files-tool-btn'], filesStyles['is-icon']]"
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
        <button
          type="button"
          :disabled="writing || recycleLoading || recycleCount === 0"
          @click="requestRestoreAll"
          :class="filesStyles['files-tool-btn']"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M4.5 12a7.5 7.5 0 1 1 2.2 5.3M4.5 12V7.5m0 4.5H9"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          全部还原…
        </button>
        <n-button
          type="primary"
          :disabled="writing || recycleLoading || recycleCount === 0"
          @click="requestEmptyRecycle"
        >
          <span :class="filesStyles['primary-btn-content']">
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
            清空回收站
          </span>
        </n-button>
      </div>
    </header>

    <p
      v-if="recyclePasswordProtected"
      style="margin-top: 12px"
      :class="sharedStyles['error-banner']"
    >
      当前账号可能开启了回收站密码；开放接口无法提交密码，还原/删除可能失败。
    </p>
    <p v-if="writeError" :class="sharedStyles['error-banner']">{{ writeError.message }}</p>
    <p v-if="recycleError" :class="sharedStyles['error-banner']">
      {{ recycleError.message }}
      <n-button text type="primary" @click="loadRecycle(0)">重试</n-button>
    </p>

    <section
      v-if="recycleSelectedItems.length"
      aria-label="回收站批量操作"
      :class="sharedStyles['batch-bar']"
    >
      <span
        >已选 <strong>{{ recycleSelectedItems.length }}</strong> 项</span
      >
      <n-button type="primary" size="small" :disabled="writing" @click="requestRestoreSelected">
        还原…
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="requestPurgeSelected">
        永久删除…
      </n-button>
      <n-button secondary size="small" :disabled="writing" @click="clearSelection">
        取消选择
      </n-button>
    </section>

    <section :class="filesStyles['files-table-wrap']">
      <n-spin :show="recycleLoading">
        <div
          v-if="recycleItems.length"
          @contextmenu="onEmptyContextMenu"
          :class="filesStyles['files-table-scroll']"
        >
          <table :class="filesStyles['files-table']">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th style="width: 110px" :class="filesStyles['files-cell-center']">大小</th>
                <th style="width: 160px" :class="filesStyles['files-cell-center']">原位置</th>
                <th style="width: 92px" :class="filesStyles['files-cell-center']">类型</th>
                <th style="width: 150px" :class="filesStyles['files-cell-center']">删除时间</th>
                <th style="width: 88px" :class="filesStyles['files-cell-center']">状态</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="item in recycleItems"
                :key="item.id"
                @contextmenu="onRowContextMenu($event, item)"
                :class="[rowChecked(item) ? filesStyles['is-selected'] : undefined]"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(item)"
                    :disabled="recycleLoading"
                    @update:checked="() => toggleSelected(item)"
                  />
                </td>
                <td>
                  <span :class="filesStyles['files-name-cell']">
                    <svg
                      v-if="item.isDirectory"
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
                    <span :title="item.name" :class="filesStyles['item-name']">{{
                      item.name
                    }}</span>
                  </span>
                </td>
                <td :class="[filesStyles['files-cell-center'], filesStyles['files-cell-num']]">
                  {{ item.isDirectory ? '—' : formatBytes(item.size) }}
                </td>
                <td :class="[filesStyles['files-cell-center'], filesStyles['files-cell-muted']]">
                  <button
                    v-if="item.parentId"
                    type="button"
                    :title="`跳转到原位置（${parentLabel(item)}）`"
                    @click="jumpToParent(item)"
                    :class="[filesStyles['files-link-btn'], filesStyles['recycle-parent-link']]"
                  >
                    {{ parentLabel(item) }}
                  </button>
                  <span
                    v-else
                    :title="item.parentName || undefined"
                    :class="filesStyles['item-name']"
                    >{{ parentLabel(item) }}</span
                  >
                </td>
                <td :class="[filesStyles['files-cell-center'], filesStyles['files-cell-muted']]">
                  {{ item.isDirectory ? '文件夹' : '文件' }}
                </td>
                <td
                  :class="[
                    filesStyles['files-cell-center'],
                    filesStyles['files-cell-muted'],
                    filesStyles['files-cell-num']
                  ]"
                >
                  {{ formatDate(item.deletedAt) }}
                </td>
                <td :class="[filesStyles['files-cell-center'], filesStyles['files-cell-muted']]">
                  {{ item.status === -1 ? '还原中' : '可还原' }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else-if="recycleLoading" :class="filesStyles['spin-placeholder']" />
        <ListEmptyState
          v-else
          variant="recycle"
          :title="!authenticated ? '未登录' : '回收站为空'"
          @contextmenu="onEmptyContextMenu"
        >
          <template v-if="!authenticated">登录后可查看回收站中的文件。</template>
          <template v-else>删除的文件会出现在这里，可在保留期内还原。</template>
        </ListEmptyState>
      </n-spin>

      <footer :class="filesStyles['files-bottom-bar']">
        <button
          type="button"
          :disabled="recycleLoading || recycleItems.length === 0"
          @click="selectAllPage"
          :class="filesStyles['files-link-btn']"
        >
          全选
        </button>
        <button
          type="button"
          :disabled="recycleLoading || recycleItems.length === 0"
          @click="invertSelection"
          :class="filesStyles['files-link-btn']"
        >
          反选
        </button>
        <span :class="filesStyles['files-count']">{{ recycleRangeLabel }}</span>
        <div :class="filesStyles['files-bottom-right']">
          <button
            type="button"
            :disabled="recycleOffset === 0 || recycleLoading"
            title="上一页"
            @click="loadRecycle(Math.max(0, recycleOffset - recyclePageSize))"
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
            :disabled="!recycleHasMore || recycleLoading"
            title="下一页"
            @click="loadRecycle(recycleOffset + recyclePageSize)"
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
              v-model:value="recyclePageSize"
              :options="recyclePageSizeOptions"
              size="small"
              style="width: 78px"
              @update:value="loadRecycle(0)"
            />
          </span>
        </div>
      </footer>
    </section>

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
  </main>
</template>
