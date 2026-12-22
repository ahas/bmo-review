<template>
  <!-- The editor's toolbar: the explorer's side, which revision, what of the file is not shown, and what can be
       done to the file, with the reviews' side last. A lone button stands in a cell of its own, since the row
       stretches what stands straight in it; how much room each cell keeps is the toolbar's. -->
  <ToolBar :label="$t('code.label.file')">
    <span>
      <UTooltip :text="props.explorerTool.label">
        <UButton
          color="neutral"
          :variant="props.explorerTool.pressed ? 'soft' : 'ghost'"
          size="sm"
          square
          :icon="props.explorerTool.icon"
          :aria-label="props.explorerTool.label"
          :aria-pressed="props.explorerTool.pressed"
          @click="props.explorerTool.onSelect()"
        />
      </UTooltip>
    </span>

    <span v-if="props.path !== null" class="min-w-0 shrink!">
      <ChoiceSelect
        :model-value="props.revision ?? undefined"
        :items="commitItems"
        value-key="value"
        size="sm"
        color="neutral"
        variant="ghost"
        icon="i-material-symbols-commit"
        :loading="commitsLoading"
        :empty="commitsFailure || undefined"
        :aria-label="$t('code.aria.choose_revision')"
        class="max-w-72 min-w-0"
        :ui="{ content: 'max-w-[min(48rem,calc(100vw-1rem))]' }"
        @update:open="(open: boolean) => open && loadCommits()"
        @update:model-value="(value: unknown) => typeof value === 'string' && emit('revision', value === props.head ? null : value)"
      >
        <template #default>
          <span class="flex min-w-0 items-baseline gap-2">
            <span class="shrink-0 font-mono">{{ shortSha(props.revision ?? "") }}</span>
            <span v-if="shownCommit !== null && !props.narrow" class="min-w-0 truncate">{{ shownCommit.subject }}</span>
          </span>
          <UBadge v-if="props.revision === props.head" size="sm" color="neutral" variant="solid" :label="$t('code.label.current')" class="shrink-0" />
        </template>
      </ChoiceSelect>
    </span>

    <span v-if="source?.cut === true && !reading" class="text-warning" role="status">{{ $t("code.shared.status.head_only") }}</span>

    <ActionGroup class="ms-auto" :actions="actions" :properties="properties" :properties-title="props.path" :label="$t('code.aria.file_menu')" />

    <span v-if="!props.narrow">
      <UTooltip :text="props.reviewsTool.label">
        <UButton
          color="neutral"
          :variant="props.reviewsTool.pressed ? 'soft' : 'ghost'"
          size="sm"
          square
          :icon="props.reviewsTool.icon"
          :aria-label="props.reviewsTool.label"
          :aria-pressed="props.reviewsTool.pressed"
          @click="props.reviewsTool.onSelect()"
        />
      </UTooltip>
    </span>
  </ToolBar>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { offeredCommits, shortSha } from "../domain/code";
import { fileSizeText } from "../domain/files";
import { refusalText } from "../domain/refusals";
import { listCommits } from "../domain/review";
import { countText } from "bmo-ui/app/domain/numbers";

import type { BarAction, BarProperty } from "bmo-ui/app/domain/tabs";
import type { Commit, FileSource } from "../../shared/types";

// The code part's toolbar (docs/screen.md): the revision picker over the commits of the file open, and the file's
// actions and properties.

interface Props {
  project: string | null;
  path: string | null;
  // The revision shown and the checkout's HEAD, as full hashes.
  revision: string | null;
  head: string | null;
  uncommitted: number;
  // The file as read, and whether a read is running.
  source: FileSource | null;
  reading: boolean;
  narrow: boolean;
  explorerTool: BarAction;
  reviewsTool: BarAction;
  actions: BarAction[];
}

const props = defineProps<Props>();
const emit = defineEmits<{ revision: [revision: string | null] }>();
const { t, locale } = useI18n();

// How many commits that touched the file the picker offers.
const COMMITS_OFFERED = 100;

// The commits that touched the file open, and what HEAD and the revision shown are, which the picker offers
// whether or not they touched it.
const commits = ref<{ path: string; touched: Commit[]; head: Commit | null; shown: Commit | null } | null>(null);
const commitsLoading = ref(false);
const commitsFailure = ref("");

const shownCommit = computed<Commit | null>(() => {
  const listed = commits.value;

  if (listed === null) {
    return null;
  }

  return [listed.shown, listed.head, ...listed.touched].find((one) => one?.id === props.revision) ?? null;
});

// A commit's time in the locale the console speaks.
const dateText = computed(() => new Intl.DateTimeFormat(locale.value, { year: "numeric", month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit" }));

// What the file standing is, for the properties viewer.
const properties = computed<BarProperty[] | null>(() => {
  if (props.path === null) {
    return null;
  }

  const commit = shownCommit.value;

  return [
    { label: t("code.shared.label.path"), value: props.path, mono: true },
    ...(props.project === null ? [] : [{ label: t("code.label.project"), value: props.project }]),
    { label: t("code.label.revision"), value: commit === null ? shortSha(props.revision ?? "") : `${commit.shortId} ${commit.subject}` },
    ...(commit === null ? [] : [{ label: t("code.label.authored"), value: `${commit.authorName} · ${dateText.value.format(new Date(commit.at))}` }]),
    ...(props.source === null ? [] : [{ label: t("code.shared.label.size"), value: fileSizeText(props.source.byteCount, locale.value) }]),
    ...(props.uncommitted > 0 ? [{ label: t("code.label.uncommitted"), value: t("code.shared.label.count", { n: countText(props.uncommitted) }) }] : [])
  ];
});

const commitItems = computed(() =>
  offeredCommits(commits.value?.touched ?? [], [commits.value?.head ?? null, shownCommit.value]).map((one) => ({
    label: `${one.shortId} ${one.subject}`,
    value: one.id,
    description: `${one.authorName} · ${dateText.value.format(new Date(one.at))}${one.id === props.head ? ` · ${t("code.label.current_mark")}` : ""}`
  }))
);

// The commits that touched the file, back from HEAD, and HEAD and the revision shown themselves.
async function loadCommits(): Promise<void> {
  const { project, path, revision } = props;

  if (!import.meta.client || project === null || path === null || commitsLoading.value || (commits.value?.path === path && commits.value.shown?.id === revision)) {
    return;
  }

  commitsLoading.value = true;
  commitsFailure.value = "";

  try {
    const [touched, head, shown] = await Promise.all([
      listCommits(project, { path, limit: COMMITS_OFFERED }),
      listCommits(project, { limit: 1 }),
      revision === null ? Promise.resolve([]) : listCommits(project, { to: revision, limit: 1 })
    ]);

    commits.value = { path, touched, head: head[0] ?? null, shown: shown[0] ?? null };
  } catch (error) {
    commitsFailure.value = refusalText(t, error, t("code.error.commits_read_failed"));
  } finally {
    commitsLoading.value = false;
  }
}

watch(
  () => [props.project, props.path],
  () => {
    commits.value = null;
    commitsFailure.value = "";
  }
);

// The commit's subject stands on the chip as soon as the file does.
watch(
  () => [props.project, props.path, props.revision],
  () => void loadCommits(),
  { immediate: true }
);
</script>
