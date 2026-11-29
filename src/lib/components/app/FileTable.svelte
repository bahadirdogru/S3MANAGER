<script lang="ts">
	import { tick, untrack } from 'svelte';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import FileIcon from '@lucide/svelte/icons/file';
	import FileImageIcon from '@lucide/svelte/icons/file-image';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import FileCodeIcon from '@lucide/svelte/icons/file-code';
	import FileArchiveIcon from '@lucide/svelte/icons/file-archive';
	import FileVideoIcon from '@lucide/svelte/icons/file-video';
	import FileAudioIcon from '@lucide/svelte/icons/file-audio';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import ArrowDownIcon from '@lucide/svelte/icons/arrow-down';
	import GlobeIcon from '@lucide/svelte/icons/globe';
	import LockIcon from '@lucide/svelte/icons/lock';
	import Loader2Icon from '@lucide/svelte/icons/loader-2';
	import FolderOpenIcon from '@lucide/svelte/icons/folder-open';
	import * as ContextMenu from '#lib/components/ui/context-menu/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as actions from '#lib/actions.js';
	import type { Item } from '#lib/api.js';
	import { extensionOf, formatDate, formatSize } from '#lib/format.js';
	import { explorer } from '#lib/stores/explorer.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';

	const IMAGE = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'ico', 'bmp', 'avif']);
	const CODE = new Set(['html', 'htm', 'css', 'js', 'mjs', 'ts', 'json', 'xml', 'py', 'rs', 'go', 'sh', 'yml', 'yaml', 'toml']);
	const TEXT = new Set(['txt', 'md', 'csv', 'log', 'ini', 'pdf']);
	const ARCHIVE = new Set(['zip', 'gz', 'tar', 'bz2', '7z', 'rar', 'xz', 'iso']);
	const VIDEO = new Set(['mp4', 'mov', 'mkv', 'webm', 'avi']);
	const AUDIO = new Set(['mp3', 'wav', 'flac', 'ogg', 'm4a']);

	function iconFor(item: Item) {
		if (item.kind === 'folder') return FolderIcon;
		const ext = extensionOf(item.name);
		if (IMAGE.has(ext)) return FileImageIcon;
		if (CODE.has(ext)) return FileCodeIcon;
		if (TEXT.has(ext)) return FileTextIcon;
		if (ARCHIVE.has(ext)) return FileArchiveIcon;
		if (VIDEO.has(ext)) return FileVideoIcon;
		if (AUDIO.has(ext)) return FileAudioIcon;
		return FileIcon;
	}

	// Virtual list: only the rows on screen (plus a margin) exist in the DOM, so a
	// folder with tens of thousands of objects stays as light as a small one.
	const ROW = 32;
	const OVERSCAN = 10;
	/** Ask for the next page while this many rows are still below the window. */
	const PREFETCH = 100;
	/** ACLs are requested once scrolling pauses, not for every row flying past. */
	const ACL_SETTLE_MS = 150;

	let scroller = $state<HTMLDivElement | null>(null);
	let scrollTop = $state(0);
	let height = $state(0);

	const rows = $derived(explorer.sorted);
	const perScreen = $derived(Math.ceil(height / ROW) + 1);
	// Clamped, because the list can shrink before the browser reports the new position.
	const first = $derived(Math.max(0, Math.min(Math.floor(scrollTop / ROW), rows.length - perScreen)));
	const start = $derived(Math.max(0, first - OVERSCAN));
	const end = $derived(Math.min(rows.length, first + perScreen + OVERSCAN));
	const visible = $derived(rows.slice(start, end));

	function scrollTo(top: number) {
		scrollTop = top;
		if (scroller) scroller.scrollTop = top;
	}

	// A different folder or search starts at the top.
	$effect(() => {
		void explorer.prefix;
		void explorer.search;
		untrack(() => scrollTo(0));
	});

	// A new page can sort in above the rows on screen (folders, size or date order);
	// move with them so the view does not jump.
	let shown: { prefix: string; rows: Item[] } = { prefix: '', rows: [] };
	$effect.pre(() => {
		const next = rows;
		untrack(() => {
			const prev = shown;
			shown = { prefix: explorer.prefix, rows: next };
			if (!scrollTop || prev.prefix !== explorer.prefix || next.length <= prev.rows.length) return;
			const top = Math.floor(scrollTop / ROW);
			const anchor = prev.rows[top]?.path;
			const moved = next.findIndex((r) => r.path === anchor) - top;
			if (moved <= 0) return;
			const target = scrollTop + moved * ROW;
			// After the DOM update, once the list is tall enough to scroll there.
			void tick().then(() => scrollTo(target));
		});
	});

	$effect(() => {
		const nearEnd = end >= rows.length - PREFETCH;
		// Reading the flags re-runs this when a page lands; an error stops it.
		const ready = !!explorer.nextToken && !explorer.loading && !explorer.loadingMore && !explorer.error;
		if (nearEnd && ready) untrack(() => void explorer.loadMore());
	});

	$effect(() => {
		const keys = rows
			.slice(first, first + perScreen)
			.filter((r) => r.kind === 'file')
			.map((r) => r.path);
		const timer = setTimeout(() => keys.forEach((k) => explorer.wantAcl(k)), ACL_SETTLE_MS);
		return () => clearTimeout(timer);
	});

	function activate(item: Item) {
		if (item.kind === 'folder') void explorer.open(item.path);
		else actions.properties(item);
	}

	const sel = $derived(explorer.selectedItems);
	const single = $derived(sel.length === 1 ? sel[0] : null);

	const columns = 'grid-cols-[minmax(0,1fr)_7rem_10rem_7.5rem]';
</script>

{#snippet sortHeader(key: 'name' | 'size' | 'modified', label: string, cls = '')}
	<button
		class="hover:text-foreground flex items-center gap-1 {cls}"
		onclick={() => explorer.toggleSort(key)}
	>
		{label}
		{#if explorer.sortKey === key}
			{#if explorer.sortDir === 1}<ArrowUpIcon class="size-3" />{:else}<ArrowDownIcon class="size-3" />{/if}
		{/if}
	</button>
{/snippet}

<div class="flex h-full flex-col">
	<div
		class="text-muted-foreground bg-muted/40 grid {columns} h-8 shrink-0 items-center gap-3 border-b px-3 text-xs font-medium"
	>
		{@render sortHeader('name', 'Ad')}
		{@render sortHeader('size', 'Boyut', 'justify-end')}
		{@render sortHeader('modified', 'Değiştirilme')}
		<span>Erişim</span>
	</div>

	<ContextMenu.Root>
		<ContextMenu.Trigger class="min-h-0 flex-1">
			<!-- Native scroll anchoring would fight the spacer rows. -->
			<div
				bind:this={scroller}
				bind:clientHeight={height}
				onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
				class="h-full overflow-auto [overflow-anchor:none]"
				role="grid"
				aria-rowcount={rows.length}
				tabindex="-1"
				oncontextmenu={(e) => {
					if (!(e.target as HTMLElement).closest('[data-row]')) explorer.clearSelection();
				}}
				onclick={(e) => {
					if (!(e.target as HTMLElement).closest('[data-row]')) explorer.clearSelection();
				}}
				onkeydown={() => {}}
			>
				{#if explorer.loading && !explorer.items.length}
					<div class="grid gap-2 p-3">
						{#each { length: 8 } as _, i (i)}
							<Skeleton class="h-7 w-full" />
						{/each}
					</div>
				{:else if explorer.error}
					<div class="grid h-full place-items-center p-6 text-center">
						<div class="grid gap-3">
							<p class="text-destructive text-sm" data-selectable>{explorer.error}</p>
							<Button variant="outline" size="sm" onclick={() => explorer.refresh()}>Tekrar dene</Button>
						</div>
					</div>
				{:else if !explorer.items.length}
					<div class="text-muted-foreground grid h-full place-items-center p-6 text-center text-sm">
						<div class="grid justify-items-center gap-2">
							<FolderOpenIcon class="size-10 opacity-40" />
							{explorer.search ? `“${explorer.search}” ile başlayan öğe yok` : 'Bu klasör boş'}
							<span class="text-xs">Dosyaları buraya sürükleyip bırakarak yükleyebilirsiniz.</span>
						</div>
					</div>
				{:else}
					<div style:height="{start * ROW}px"></div>
					{#each visible as item, i (item.path)}
						{@const Icon = iconFor(item)}
						{@const selected = explorer.selected.has(item.path)}
						{@const acl = explorer.acls.get(item.path)}
						<div
							data-row
							role="row"
							aria-rowindex={start + i + 1}
							tabindex="-1"
							aria-selected={selected}
							style:height="{ROW}px"
							class="grid {columns} cursor-default items-center gap-3 px-3 text-sm
								{selected ? 'bg-selected' : 'hover:bg-muted/60'}"
							onclick={(e) => explorer.click(item, e)}
							ondblclick={() => activate(item)}
							oncontextmenu={() => explorer.contextSelect(item)}
							onkeydown={() => {}}
						>
							<span class="flex min-w-0 items-center gap-2">
								<Icon class="size-4 shrink-0 {item.kind === 'folder' ? 'text-primary' : 'text-muted-foreground'}" />
								<span class="truncate" title={item.name}>{item.name}</span>
							</span>
							<span class="text-muted-foreground text-right tabular-nums">
								{item.kind === 'file' ? formatSize(item.size) : ''}
							</span>
							<span class="text-muted-foreground tabular-nums">{formatDate(item.modified)}</span>
							<span class="text-muted-foreground flex items-center gap-1 text-xs whitespace-nowrap">
								{#if item.kind === 'file'}
									{#if acl === 'public-read'}
										<GlobeIcon class="text-warning size-3.5" /> Herkese açık
									{:else if acl === 'private'}
										<LockIcon class="size-3.5" /> Özel
									{:else if session.credentials?.auth === 'anonymous'}
										<span class="opacity-50">—</span>
									{:else}
										<span class="opacity-50">…</span>
									{/if}
								{/if}
							</span>
						</div>
					{/each}
					<div style:height="{(rows.length - end) * ROW}px"></div>
					{#if explorer.nextToken}
						<div class="text-muted-foreground flex h-10 items-center justify-center gap-2 text-xs">
							<Loader2Icon class="size-3.5 animate-spin" /> Daha fazla yükleniyor…
						</div>
					{/if}
				{/if}
			</div>
		</ContextMenu.Trigger>

		<ContextMenu.Content class="w-56">
			{#if sel.length}
				{#if single?.kind === 'folder'}
					<ContextMenu.Item onclick={() => explorer.open(single.path)}>Aç</ContextMenu.Item>
					<ContextMenu.Item onclick={() => actions.exportList(single.path)}>Dosya listesini indir (.txt)…</ContextMenu.Item>
				{/if}
				<ContextMenu.Item onclick={() => actions.download()}>
					{sel.length > 1 ? `Seçilenleri İndir (${sel.length})` : 'İndir'}
				</ContextMenu.Item>
				<ContextMenu.Item onclick={() => actions.downloadZip()}>ZIP olarak indir…</ContextMenu.Item>
				{#if single?.kind === 'file'}
					<ContextMenu.Item onclick={() => actions.share(single, 3)}>Paylaş (3 Gün)</ContextMenu.Item>
					<ContextMenu.Item onclick={() => actions.share(single, 7)}>Paylaş (7 Gün)</ContextMenu.Item>
					<ContextMenu.Item onclick={() => actions.versions(single)}>Sürümler…</ContextMenu.Item>
					<ContextMenu.Item onclick={() => actions.properties(single)}>
						Özellikler <ContextMenu.Shortcut>Enter</ContextMenu.Shortcut>
					</ContextMenu.Item>
				{/if}
				<ContextMenu.Separator />
				{#if single}
					<ContextMenu.Item onclick={() => actions.rename(single)}>
						Yeniden Adlandır <ContextMenu.Shortcut>F2</ContextMenu.Shortcut>
					</ContextMenu.Item>
				{/if}
				<ContextMenu.Item onclick={() => actions.copyTo()}>
					Kopyala… <ContextMenu.Shortcut>Ctrl+C</ContextMenu.Shortcut>
				</ContextMenu.Item>
				<ContextMenu.Item onclick={() => actions.moveTo()}>
					Taşı… <ContextMenu.Shortcut>Ctrl+X</ContextMenu.Shortcut>
				</ContextMenu.Item>
				<ContextMenu.Separator />
				<ContextMenu.Item variant="destructive" onclick={() => actions.remove()}>
					{sel.length > 1 ? `Seçilenleri Sil (${sel.length})` : 'Sil'}
					<ContextMenu.Shortcut>Del</ContextMenu.Shortcut>
				</ContextMenu.Item>
				<ContextMenu.Separator />
			{/if}
			<ContextMenu.Item onclick={() => actions.newFolder()}>Yeni Klasör</ContextMenu.Item>
			<ContextMenu.Item onclick={() => actions.pickUploadFiles()}>Dosya Yükle</ContextMenu.Item>
			<ContextMenu.Item onclick={() => actions.pickUploadFolder()}>Klasör Yükle</ContextMenu.Item>
			<ContextMenu.Separator />
			<ContextMenu.Item onclick={() => explorer.selectAll()}>
				Tümünü Seç <ContextMenu.Shortcut>Ctrl+A</ContextMenu.Shortcut>
			</ContextMenu.Item>
			{#if sel.length}
				<ContextMenu.Item onclick={() => explorer.clearSelection()}>
					Seçimi Bırak <ContextMenu.Shortcut>Esc</ContextMenu.Shortcut>
				</ContextMenu.Item>
			{/if}
			{#if !sel.length}
				<ContextMenu.Item onclick={() => actions.exportList()}>Bu klasörün listesini indir (.txt)…</ContextMenu.Item>
			{/if}
			<ContextMenu.Item onclick={() => explorer.refresh()}>
				Yenile <ContextMenu.Shortcut>F5</ContextMenu.Shortcut>
			</ContextMenu.Item>
		</ContextMenu.Content>
	</ContextMenu.Root>
</div>
