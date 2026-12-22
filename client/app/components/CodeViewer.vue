<template>
  <!-- The code part: the open files as tabs, one toolbar under them with the revision and what can be done to
       the file, and the file itself in the read-only editor, with the comments of the revision shown beside and
       between its lines. -->
  <div class="flex min-h-0 flex-col">
    <TabBar
      v-if="props.tabs.length > 0"
      :label="$t('code.aria.open_files')"
      :tabs="barTabs"
      :active="props.path"
      @update:active="emit('tab', $event)"
      @close="emit('close-tabs', $event)"
      @move="(from: number, to: number) => emit('move-tab', from, to)"
      @pin="(id: string, on: boolean) => emit('pin-tab', id, on)"
    />

    <CodeToolbar
      :project="props.project"
      :path="props.path"
      :revision="props.revision"
      :head="props.head"
      :uncommitted="props.uncommitted"
      :source="source"
      :reading="reading"
      :narrow="props.narrow"
      :explorer-tool="props.explorerTool"
      :reviews-tool="props.reviewsTool"
      :actions="actions"
      @revision="emit('revision', $event)"
    />

    <div v-if="props.path === null" class="flex flex-col items-center gap-3 p-6 text-center">
      <p class="text-sm text-muted">{{ $t("code.message.choose_file") }}</p>
      <UButton v-if="props.narrow" size="sm" color="neutral" variant="subtle" :icon="props.explorerTool.icon" :label="$t('code.action.explorer')" @click="props.explorerTool.onSelect()" />
    </div>

    <template v-else>
      <div v-if="props.head !== null && props.revision !== props.head" class="flex shrink-0 items-center gap-2 border-b border-default bg-elevated px-3 py-1 text-sm" role="status">
        <UIcon name="i-material-symbols-history" class="size-4 shrink-0 text-toned" />
        <i18n-t :keypath="'code.message.viewing_past_revision'" tag="span" scope="global" class="min-w-0 flex-1 text-default">
          <template #revision><span class="font-mono">{{ shortSha(props.revision ?? "") }}</span></template>
        </i18n-t>
        <UButton size="sm" color="neutral" variant="subtle" :label="$t('code.action.to_current')" @click="emit('revision', null)" />
      </div>

      <ContentSkeleton v-if="reading || (source !== null && source.text != null && !editorReady)" class="p-3" :label="$t('code.shared.status.source_loading')">
        <SkeletonText :lines="10" size="sm" lastWidth="w-1/3" />
      </ContentSkeleton>
      <div v-else-if="failed !== ''" role="alert" class="flex flex-col items-start gap-2 p-3">
        <p class="text-sm text-error">{{ failed }}</p>
        <UButton size="sm" color="neutral" variant="subtle" :label="$t('code.shared.action.refresh')" @click="retry" />
      </div>
      <p v-else-if="source !== null && source.text == null" class="p-3 text-sm text-muted">
        {{ $t("code.status.binary_file", { n: countText(source.byteCount) }) }}
      </p>
    </template>

    <!-- The box the editor fills. Vue never puts anything in it; the editor writes into it once the page is the
         browser's own, and it is hidden rather than taken down so the editor outlives every file it shows.

         The box is also what the code's own menu opens on (go-to-definition for the word pressed, add-a-comment
         for the lines), and the menu's trigger draws nothing of its own, so the box keeps its own place in the
         layout. The word under the press is read before the menu opens: a mouse says so with its own menu event,
         a finger with a press it goes on holding. -->
    <UContextMenu :items="codeMenu" :disabled="!standing">
      <div
        v-show="standing && editorReady"
        ref="box"
        class="min-h-0 flex-1 overflow-hidden"
        :aria-label="$t('code.shared.label.code')"
        @pointerdown.capture="notePointer"
        @contextmenu.capture="noteMenu"
      />
    </UContextMenu>

    <!-- What stands between the code lines: each line comment of the revision shown folded to one cell, and the
         box a new line comment is written in. Each is sent into a zone the editor keeps open for it. The writing
         box draws no frame of its own, so its zone draws the one that sets it apart from the code. -->
    <template v-for="zone in zoneList" :key="zone.key">
      <Teleport v-if="zoneNodes.get(zone.key)" :to="zoneNodes.get(zone.key)">
        <div :ref="(element) => watchZone(zone.key, element as HTMLElement | null)" class="px-2 py-1 font-sans">
          <div v-if="zone.kind === 'composer' && chosen !== null" class="rounded-lg border border-default bg-default p-2">
            <CodeReviewComposer
              :place="choicePlace"
              :revision="shortSha(props.revision ?? '')"
              :reviews="props.reviews"
              :target="props.target"
              :busy="posting"
              :failure="postFailure"
              @send="postLines"
              @cancel="clearChoice"
            />
          </div>
          <button
            v-else-if="zone.placed !== null"
            type="button"
            class="flex w-full max-w-3xl items-center gap-2 rounded-md border px-2 py-2 text-start focus-inset"
            :class="zone.placed.review.id === props.openReview ? 'border-accented bg-elevated active:bg-accented' : 'border-default bg-default hover:bg-elevated active:bg-accented'"
            @click="emit('open-review', zone.placed.review.id)"
          >
            <UIcon name="i-material-symbols-chat-outline" class="size-3.5 shrink-0 text-toned" />
            <span v-if="!props.narrow" class="max-w-48 shrink-0 truncate text-sm text-muted">{{ zone.placed.review.title }}</span>
            <span class="shrink-0 text-sm font-medium text-toned">{{ zone.placed.comment.authorName }}</span>
            <span class="min-w-0 flex-1 truncate text-sm text-highlighted">{{ zone.placed.comment.text }}</span>
          </button>
        </div>
      </Teleport>
    </template>

    <!-- What a choice of lines turns into: beside a drag's end on a wide screen, and at the foot of the code on a
         narrow one, where the box itself opens as a sheet. These act on the lines chosen, not the screen's create
         button, so they carry their word alone. -->
    <UButton
      v-if="dragged !== null && !props.narrow && chosen === null"
      size="sm"
      :label="$t('code.action.add_comment')"
      class="fixed z-20 shadow-md"
      :style="{ top: `${dragged.rect.top + dragged.rect.height + 4}px`, left: `${dragged.rect.left}px` }"
      @click="chooseDragged"
    />

    <div v-if="props.narrow && (chosen !== null || dragged !== null)" class="flex shrink-0 items-center gap-2 border-t border-default bg-elevated p-2">
      <span class="min-w-0 flex-1 truncate text-sm text-highlighted">
        <span class="font-mono">{{ narrowPlace }}</span>
      </span>
      <UButton size="sm" color="neutral" variant="ghost" :label="$t('code.shared.action.cancel')" @click="clearChoice" />
      <UButton size="sm" :label="$t('code.action.add_comment')" @click="openSheet" />
    </div>

    <CodeDefinitionList v-model:open="choicesOpen" :definitions="choices" :at="choicesAt" @go="chooseDefinition" />

    <CodeReviewSheet
      v-model:open="sheetOpen"
      :kind="chosen === null || chosen.start === chosen.end ? 'line' : 'range'"
      :place="choicePlace"
      :revision="shortSha(props.revision ?? '')"
      :reviews="props.reviews"
      :target="props.target"
      :busy="posting"
      :failure="postFailure"
      @send="postLines"
    />
  </div>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { lineChoice, lineComments, linesPlace, placeText, readingPlaces, shortSha } from "../domain/code";
import { useInlineComments } from "../domain/kept";
import { refusalText } from "../domain/refusals";
import { findDefinitions, postComment, readFile } from "../domain/review";
import { fileIcon } from "bmo-ui/app/domain/file-icons";
import { countText } from "bmo-ui/app/domain/numbers";
import { useDarkScheme } from "bmo-ui/app/domain/scheme";
import { fileTabLabel } from "bmo-ui/app/domain/tabs";

import type { ContextMenuItem } from "@nuxt/ui";
import type { CommentPlace, OpenTab } from "../domain/code";
import type { CommentDraft } from "../domain/review";
import type { CodePoint, LineSelection, ReviewView } from "../domain/review-view";
import type { BarAction, BarTab } from "bmo-ui/app/domain/tabs";
import type { Definition, FileSource, PlacedComment, Review } from "../../shared/types";

// The code review's code part (docs/screen.md). The file is read out of the revision the screen stands on, never
// out of the working tree, and a line comment is written against that same revision. The editor is a browser's
// and is fetched once the part is on the screen.

interface Props {
  project: string | null;
  tabs: OpenTab[];
  path: string | null;
  // The revision shown and the checkout's HEAD, as full hashes.
  revision: string | null;
  head: string | null;
  uncommitted: number;
  line: number | null;
  // The comments at the revision shown; this part stands the line comments of the file open.
  placed: PlacedComment[];
  // The reviews of the revision shown, which a new comment may go into, and the one it goes into by default.
  reviews: Review[];
  target: number | null;
  openReview: number | null;
  narrow: boolean;
  // The explorer beside the code: folded on a wide screen, a sheet from the bottom on a phone. It stands first
  // in the toolbar, on the explorer's side.
  explorerTool: BarAction;
  // The reviews beside the code, on the other side. On a phone it is one of the actions.
  reviewsTool: BarAction;
  // The screen's own tools, which stand after the file's actions.
  tools?: readonly BarAction[];
}

const props = withDefaults(defineProps<Props>(), { tools: () => [] });
const { t } = useI18n();

const emit = defineEmits<{
  tab: [path: string];
  "close-tabs": [paths: string[]];
  "move-tab": [from: number, to: number];
  "pin-tab": [path: string, on: boolean];
  revision: [revision: string | null];
  "open-review": [id: number];
  // A comment written into a review, which the review part then opens.
  posted: [reviewId: number];
  new: [place: CommentPlace];
  // Where a name is declared, and the line the reader asked from: what the place they are leaving keeps. Null
  // where the address was already told, which is what happens before a list goes up.
  definition: [place: { path: string; line: number; from: number | null }];
  // The line the reader stands on, told before a list of places goes up over it. The list waits for the address
  // to carry it, since on a narrow screen the list puts a step of its own into the history and a line written
  // after that would land on the list's step instead of the reader's.
  origin: [line: number, done: () => void];
}>();

const source = ref<FileSource | null>(null);
const reading = ref(false);
const failed = ref("");
const editorReady = ref(false);
const inline = useInlineComments();
const chosen = ref<{ start: number; end: number } | null>(null);
const dragged = ref<LineSelection | null>(null);
// Where the last press landed, and where the cursor stands. The first is what the code's menu acts on, the
// second what the file's own go-to-definition acts on, which is the route a phone has.
const pressed = ref<CodePoint | null>(null);
const cursor = ref<CodePoint | null>(null);
const seeking = ref(false);
// The places a name is declared in, when it is declared in more than one, and where on the screen the name that
// was asked about stands.
const choices = ref<Definition[]>([]);
const choicesAt = ref<{ top: number; left: number; height: number } | null>(null);
const choicesOpen = ref(false);
const sheetOpen = ref(false);
const posting = ref(false);
const postFailure = ref("");
const zoneNodes = shallowRef(new Map<string, HTMLElement>());
const box = useTemplateRef<HTMLElement>("box");
const dark = useDarkScheme();
// Where each open file was being read, so going back to a tab goes back to that place. What is remembered belongs
// to the version it was read in, which is why the revision is asked for with the path.
const readAt = readingPlaces();
let view: ReviewView | null = null;
let asked = 0;
let shownKey: string | null = null;

const standing = computed(() => props.path !== null && !reading.value && failed.value === "" && source.value !== null && source.value.text != null);

const barTabs = computed<BarTab[]>(() => {
  const paths = props.tabs.map((tab) => tab.path);

  return props.tabs.map((tab) => ({ id: tab.path, label: fileTabLabel(paths, tab.path), title: tab.path, icon: fileIcon(tab.path), mono: true, pinned: tab.pinned === true }));
});

// What can be done to the file standing, at the right end of the toolbar. On a phone the reviews are one of them.
const actions = computed<BarAction[]>(() => {
  const path = props.path;
  const side = props.narrow ? [props.reviewsTool] : [];

  if (path === null) {
    return [...side, ...props.tools];
  }

  return [
    ...side,
    {
      id: "definition",
      label: t("code.action.go_to_definition"),
      icon: "i-material-symbols-arrow-outward",
      disabled: cursor.value?.word == null,
      loading: seeking.value,
      onSelect: () => void goToDefinition(cursor.value)
    },
    { id: "inline", label: t("code.action.show_line_comments"), icon: "i-material-symbols-sms-outline", pressed: inline.value, onSelect: () => (inline.value = !inline.value) },
    { id: "comment", label: t("code.label.comment_file"), icon: "i-material-symbols-add-comment-outline", onSelect: () => emit("new", { kind: "file", path, line: null, endLine: null }) },
    ...props.tools
  ];
});

// The code's own menu, which is where go-to-definition stands beside add-a-comment. Each item reads the press as
// it is pressed rather than as the menu was drawn, so an item is right even where the menu was drawn from what
// the press before it left.
const codeMenu = computed<ContextMenuItem[][]>(() => [
  [
    {
      label: t("code.action.go_to_definition"),
      icon: "i-material-symbols-arrow-outward",
      disabled: pressed.value?.word == null,
      onSelect: () => void goToDefinition(pressed.value)
    },
    {
      label: t("code.action.add_comment"),
      icon: "i-material-symbols-add-comment-outline",
      disabled: commentLines() === null,
      onSelect: () => commentHere()
    }
  ]
]);

// The line comments of the file and revision shown, in line order.
const linePlaced = computed(() => lineComments(props.placed, props.path));

const choicePlace = computed(() => {
  if (chosen.value === null || props.path === null) {
    return "";
  }

  const place = linesPlace(props.path, chosen.value);

  return placeText(t, place, place.kind);
});

const narrowPlace = computed(() => {
  const lines = chosen.value ?? dragged.value;

  if (lines === null) return "";

  return lines.start === lines.end ? t("code.shared.label.line_number", { n: lines.start }) : t("code.shared.label.line_range", { from: lines.start, to: lines.end });
});

interface ZoneItem {
  key: string;
  afterLine: number;
  kind: "comment" | "composer";
  placed: PlacedComment | null;
}

const zoneList = computed<ZoneItem[]>(() => {
  if (!standing.value) {
    return [];
  }

  const zones: ZoneItem[] = inline.value
    ? linePlaced.value.map((placed) => ({
        key: `comment:${placed.comment.id}`,
        afterLine: placed.comment.endLine ?? placed.comment.line ?? 1,
        kind: "comment",
        placed
      }))
    : [];

  if (chosen.value !== null && !props.narrow) {
    zones.push({ key: "composer", afterLine: chosen.value.end, kind: "composer", placed: null });
  }

  return zones;
});

// Every zone's filling is measured, and the editor told the height, whenever it changes.
const observers = new Map<string, ResizeObserver>();

function watchZone(key: string, element: HTMLElement | null): void {
  observers.get(key)?.disconnect();
  observers.delete(key);

  if (element === null || typeof ResizeObserver === "undefined") {
    return;
  }

  const observer = new ResizeObserver(() => view?.resize(key, Math.ceil(element.getBoundingClientRect().height)));

  observer.observe(element);
  observers.set(key, observer);
}

function placeZones(): void {
  if (view === null) {
    return;
  }

  zoneNodes.value = view.zones(zoneList.value.map((zone) => ({ key: zone.key, afterLine: zone.afterLine })));
}

// A press on a comment's mark opens the review it was written into.
const markReviews = computed(() => new Map(linePlaced.value.map((placed) => [placed.comment.id, placed.review.id])));

function placeMarks(): void {
  view?.mark(
    linePlaced.value.map(({ comment }) => ({ id: comment.id, start: comment.line ?? 1, end: comment.endLine ?? comment.line ?? 1 })),
    chosen.value
  );
}

function clearChoice(): void {
  chosen.value = null;
  dragged.value = null;
  postFailure.value = "";
  sheetOpen.value = false;
}

function chooseDragged(): void {
  if (dragged.value === null) {
    return;
  }

  chosen.value = { start: dragged.value.start, end: dragged.value.end };
  dragged.value = null;
  postFailure.value = "";
}

function openSheet(): void {
  chooseDragged();

  if (chosen.value !== null) {
    sheetOpen.value = true;
  }
}

// What the code's menu opens on. A mouse's right press raises the browser's own menu event; a finger raises
// nothing but a press it goes on holding, which the menu itself waits out. Both are read here, before the menu
// stands, so what it offers is the word that was actually pressed.
function notePointer(event: PointerEvent): void {
  if (event.pointerType === "mouse" && event.button !== 2) {
    return;
  }

  pressed.value = view?.pointAt(event.clientX, event.clientY) ?? null;
}

function noteMenu(event: MouseEvent): void {
  pressed.value = view?.pointAt(event.clientX, event.clientY) ?? null;
}

// What add-a-comment in the menu would write on: the lines already chosen, the lines just dragged, or the one
// line the press landed on.
function commentLines(): { start: number; end: number } | null {
  if (chosen.value !== null) {
    return chosen.value;
  }

  if (dragged.value !== null) {
    return { start: dragged.value.start, end: dragged.value.end };
  }

  return pressed.value === null ? null : { start: pressed.value.line, end: pressed.value.line };
}

function commentHere(): void {
  const lines = commentLines();

  if (lines === null) {
    return;
  }

  dragged.value = null;
  postFailure.value = "";
  chosen.value = lines;

  // On a wide screen the box opens among the lines themselves; on a narrow one it rises from the bottom edge, as
  // it does when the bar below the code asks for it.
  if (props.narrow) {
    sheetOpen.value = true;
  }
}

// Where a name is declared at the revision being shown. One place is gone to; several stand as a list the reader
// chooses from, at the name itself. Nothing found is nothing at all (no notice and no mark), and so is an answer
// that arrives after the reader has moved to another file.
async function goToDefinition(point: CodePoint | null): Promise<void> {
  const { project, path, revision } = props;
  const name = point?.word ?? null;

  if (name === null || point === null || project === null || path === null || revision === null || seeking.value) {
    return;
  }

  seeking.value = true;

  try {
    const found = await findDefinitions(project, { name, path, revision });

    if (path !== props.path || revision !== props.revision) {
      return;
    }

    const first = found[0];

    if (first === undefined) {
      return;
    }

    if (found.length === 1) {
      emit("definition", { path: first.path, line: first.line, from: point.line });

      return;
    }

    // The list stands over the place the reader is in, and on a narrow screen it puts a step of its own into the
    // history while it stands. So the address is told where they stand and the list waits for it, rather than
    // writing it afterwards onto the step that now stands between.
    await new Promise<void>((settled) => emit("origin", point.line, settled));

    choices.value = found;
    choicesAt.value = point.rect;
    choicesOpen.value = true;
  } catch {
    // A jump that cannot be made, a word the search does not take among them, is not news the reader has to act
    // on.
  } finally {
    seeking.value = false;
  }
}

// A place chosen off the list. The address was told where the reader stands when the list went up, so the jump
// itself has nothing left to leave behind.
function chooseDefinition(one: Definition): void {
  choicesOpen.value = false;
  emit("definition", { path: one.path, line: one.line, from: null });
}

async function postLines(draft: CommentDraft): Promise<void> {
  const lines = chosen.value;
  const { project, path, revision } = props;

  if (lines === null || project === null || path === null || revision === null || posting.value) {
    return;
  }

  posting.value = true;
  postFailure.value = "";

  try {
    const posted = await postComment(project, revision, linesPlace(path, lines), draft);

    clearChoice();
    emit("posted", posted.reviewId);
  } catch (error) {
    postFailure.value = refusalText(t, error, t("code.error.comment_post_failed"));
  } finally {
    posting.value = false;
  }
}

async function load(): Promise<void> {
  const { project, path, revision } = props;

  if (project === null || path === null || revision === null) {
    source.value = null;

    return;
  }

  const key = `${revision}:${path}`;

  if (key === shownKey && source.value !== null && failed.value === "") {
    goToLine();

    return;
  }

  if (view !== null && shownKey !== null && source.value !== null) {
    readAt.keep(source.value.revision, source.value.path, view.topLine());
  }

  const mine = ++asked;

  reading.value = true;
  failed.value = "";
  clearChoice();
  pressed.value = null;
  cursor.value = null;
  choicesOpen.value = false;
  choices.value = [];

  try {
    const read = await readFile(project, path, revision);

    if (mine !== asked) {
      return;
    }

    source.value = read;
    shownKey = key;
  } catch (error) {
    if (mine !== asked) {
      return;
    }

    source.value = null;
    shownKey = null;
    failed.value = refusalText(t, error, t("code.shared.error.file_read_failed"));
  }

  reading.value = false;
  await nextTick();
  showSource();
}

function showSource(): void {
  if (view === null || source.value === null || source.value.text == null) {
    return;
  }

  const kept = props.line === null ? readAt.taken(source.value.revision, source.value.path) : null;

  view.show(source.value.text, source.value.path, props.line);

  if (kept !== null) {
    view.setTopLine(kept);
  }

  placeMarks();
  placeZones();
}

function goToLine(): void {
  if (view !== null && props.line !== null) {
    view.reveal(props.line);
  }
}

async function prepareEditor(): Promise<void> {
  if (!import.meta.client || view !== null) {
    return;
  }

  try {
    const { openReviewView } = await import("../domain/review-view");

    if (box.value === null) {
      return;
    }

    view = openReviewView(t, box.value, dark.value);

    // A press in the margin chooses that line; a second press widens the choice when it was asked to, with shift
    // on a keyboard's screen and always on a narrow one, where a finger has no shift.
    view.onLine((line, widen) => {
      dragged.value = null;
      postFailure.value = "";
      chosen.value = lineChoice(chosen.value !== null && (widen || props.narrow) ? chosen.value.start : null, line);
    });
    view.onMark((id) => {
      const review = markReviews.value.get(id);

      if (review !== undefined) {
        emit("open-review", review);
      }
    });
    view.onSelection((selection) => {
      dragged.value = selection;
    });
    view.onCursor((point) => {
      cursor.value = point;
    });
    view.onDefinition((point) => void goToDefinition(point));
    editorReady.value = true;
    showSource();
  } catch (error) {
    failed.value = refusalText(t, error, t("code.shared.error.editor_failed"));
  }
}

async function retry(): Promise<void> {
  shownKey = null;
  await load();
  await prepareEditor();
}

watch(() => [props.project, props.path, props.revision], () => void load());
watch(() => props.line, () => goToLine());
watch([linePlaced, chosen], () => placeMarks());
watch(zoneList, () => placeZones());
watch(dark, (on) => view?.paint(on));

onMounted(async () => {
  void load();
  await prepareEditor();
});

onBeforeUnmount(() => {
  asked++;

  for (const observer of observers.values()) {
    observer.disconnect();
  }

  view?.close();
  view = null;
});
</script>
