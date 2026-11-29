<script lang="ts">
	import CheckIcon from '@lucide/svelte/icons/check';
	import ChevronsUpDownIcon from '@lucide/svelte/icons/chevrons-up-down';
	import DatabaseIcon from '@lucide/svelte/icons/database';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as actions from '#lib/actions.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { ui } from '#lib/stores/ui.svelte.js';

	const c = $derived(session.credentials);
	const host = (endpoint: string) => endpoint.replace(/^https?:\/\//, '');
</script>

<DropdownMenu.Root>
	<DropdownMenu.Trigger>
		{#snippet child({ props })}
			<Button {...props} variant="ghost" class="h-10 gap-2 px-2" title="Bağlantı değiştir" disabled={!!ui.busy}>
				<span class="text-left leading-tight">
					<span class="block max-w-40 truncate text-sm font-semibold">{c?.bucket}</span>
					<span class="text-muted-foreground block max-w-40 truncate text-[11px] font-normal">
						{session.profile && session.profile !== c?.bucket ? `${session.profile} · ` : ''}{c ? host(c.endpoint) : ''}
					</span>
				</span>
				<ChevronsUpDownIcon class="text-muted-foreground" />
			</Button>
		{/snippet}
	</DropdownMenu.Trigger>
	<DropdownMenu.Content class="w-72" align="start">
		{#each session.profiles as p (p.name)}
			<DropdownMenu.Item disabled={p.name === session.profile} onSelect={() => void actions.switchProfile(p)}>
				<span class="min-w-0 flex-1 leading-tight">
					<span class="block truncate">{p.name}</span>
					<span class="text-muted-foreground block truncate text-[11px]">
						{p.credentials.bucket} · {host(p.credentials.endpoint)}
					</span>
				</span>
				{#if p.name === session.profile}<CheckIcon class="text-primary" />{/if}
			</DropdownMenu.Item>
		{/each}
		{#if session.profiles.length}<DropdownMenu.Separator />{/if}
		<DropdownMenu.Item onSelect={() => (ui.buckets = true)}>
			<DatabaseIcon /> Bucket'lar…
		</DropdownMenu.Item>
		<DropdownMenu.Item onSelect={() => void actions.disconnect({ newProfile: true })}>
			<PlusIcon /> Yeni bağlantı…
		</DropdownMenu.Item>
	</DropdownMenu.Content>
</DropdownMenu.Root>
