<script lang="ts">
	import DownloadIcon from '@lucide/svelte/icons/download';
	import Loader2Icon from '@lucide/svelte/icons/loader-2';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as actions from '#lib/actions.js';
	import { api, errorText, type VersionList } from '#lib/api.js';
	import { formatDate, formatSize } from '#lib/format.js';
	import { ui } from '#lib/stores/ui.svelte.js';

	let list = $state<VersionList | null>(null);
	let error = $state<string | null>(null);

	const note = $derived.by(() => {
		if (list?.versioning === 'off') return 'Bu bucket’ta sürümleme kapalı; yalnızca güncel nesne var.';
		if (list?.versioning === 'suspended') return 'Sürümleme askıya alınmış; yeni yazmalar eski sürümü korumaz.';
		return '';
	});

	$effect(() => {
		const item = ui.versions;
		list = null;
		error = null;
		if (!item) return;
		api
			.listVersions(item.path)
			.then((r) => ui.versions === item && (list = r))
			.catch((e) => ui.versions === item && (error = errorText(e)));
	});
</script>

<Dialog.Root open={!!ui.versions} onOpenChange={(o) => !o && (ui.versions = null)}>
	<Dialog.Content class="sm:max-w-2xl">
		<Dialog.Header>
			<Dialog.Title>Sürümler</Dialog.Title>
			<Dialog.Description class="truncate" title={ui.versions?.path}>{ui.versions?.path}</Dialog.Description>
		</Dialog.Header>

		{#if note}<p class="text-muted-foreground text-xs">{note}</p>{/if}

		<div class="max-h-80 min-h-32 overflow-auto rounded-md border">
			{#if error}
				<p class="text-destructive p-4 text-center text-sm break-words" data-selectable>{error}</p>
			{:else if !list}
				<div class="text-muted-foreground flex items-center justify-center gap-2 p-8 text-sm">
					<Loader2Icon class="size-4 animate-spin" /> Yükleniyor…
				</div>
			{:else}
				{#each list.versions as v (`${v.id}:${v.deleteMarker}`)}
					<div class="hover:bg-muted/50 grid grid-cols-[9rem_6rem_minmax(0,1fr)_auto] items-center gap-3 px-3 py-1.5 text-xs">
						<span class="tabular-nums">{formatDate(v.modified)}</span>
						<span class="text-muted-foreground text-right tabular-nums">{v.deleteMarker ? '' : formatSize(v.size)}</span>
						<span class="flex min-w-0 items-center gap-2">
							<span class="text-muted-foreground truncate font-mono" title={v.id} data-selectable>{v.id}</span>
							{#if v.latest}<Badge variant="secondary">Güncel</Badge>{/if}
							{#if v.deleteMarker}<Badge variant="destructive">Silme işareti</Badge>{/if}
						</span>
						<Button
							size="icon-sm"
							variant="ghost"
							title="Bu sürümü indir"
							disabled={v.deleteMarker}
							onclick={() => ui.versions && actions.downloadVersion(ui.versions, v)}
						>
							<DownloadIcon />
						</Button>
					</div>
				{:else}
					<p class="text-muted-foreground p-4 text-center text-sm">Sürüm bulunamadı.</p>
				{/each}
			{/if}
		</div>

		<Dialog.Footer>
			<Button variant="outline" onclick={() => (ui.versions = null)}>Kapat</Button>
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>
