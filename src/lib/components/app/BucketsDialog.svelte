<script lang="ts">
	import { untrack } from 'svelte';
	import { toast } from 'svelte-sonner';
	import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
	import Loader2Icon from '@lucide/svelte/icons/loader-2';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import RefreshCwIcon from '@lucide/svelte/icons/refresh-cw';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import * as actions from '#lib/actions.js';
	import { api, errorText, type BucketInfo } from '#lib/api.js';
	import { BUCKET_NAME, BUCKET_NAME_HINT, formatDate } from '#lib/format.js';
	import { dialogs } from '#lib/stores/dialogs.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { ui } from '#lib/stores/ui.svelte.js';

	let buckets = $state<BucketInfo[] | null>(null);
	let loading = $state(false);
	let error = $state<string | null>(null);
	let manual = $state('');

	/** Bucket whose policy is being edited. */
	let policyOf = $state<string | null>(null);
	let policy = $state('');
	let savedPolicy = $state('');
	let policyLoading = $state(false);
	let policyError = $state<string | null>(null);
	let saving = $state(false);

	const current = $derived(session.credentials?.bucket);

	$effect(() => {
		if (!ui.buckets) return;
		policyOf = null;
		manual = '';
		buckets = null;
		untrack(() => void load());
	});

	async function load() {
		loading = true;
		error = null;
		try {
			buckets = await api.listBuckets();
		} catch (e) {
			// Keys limited to one bucket cannot list the account's buckets.
			buckets = null;
			error = errorText(e);
		} finally {
			loading = false;
		}
	}

	async function open(name: string) {
		if (await actions.openBucket(name)) ui.buckets = false;
	}

	function openManual(e: SubmitEvent) {
		e.preventDefault();
		const name = manual.trim();
		if (!BUCKET_NAME.test(name)) return void toast.error(BUCKET_NAME_HINT);
		void open(name);
	}

	async function create() {
		const name = await dialogs.prompt({
			title: 'Yeni Bucket',
			label: 'Bucket adı',
			confirmText: 'Oluştur',
			validate: (v) => (BUCKET_NAME.test(v.trim()) ? null : BUCKET_NAME_HINT)
		});
		if (!name) return;
		try {
			await api.createBucket(name);
			toast.success(`“${name}” oluşturuldu`);
			await load();
		} catch (e) {
			toast.error(errorText(e));
		}
	}

	async function remove(name: string) {
		const typed = await dialogs.prompt({
			title: `“${name}” bucket'ı silinsin mi?`,
			description: 'Yalnızca boş bucket silinebilir. Bu işlem geri alınamaz. Onaylamak için bucket adını yazın.',
			label: 'Bucket adı',
			confirmText: 'Sil',
			validate: (v) => (v.trim() === name ? null : 'Ad eşleşmiyor')
		});
		if (typed !== name) return;
		try {
			await api.deleteBucket(name);
			toast.success(`“${name}” silindi`);
			await load();
		} catch (e) {
			toast.error(errorText(e));
		}
	}

	const pretty = (json: string) => {
		try {
			return JSON.stringify(JSON.parse(json), null, 2);
		} catch {
			return json;
		}
	};

	async function editPolicy(name: string) {
		policyOf = name;
		policy = savedPolicy = '';
		policyError = null;
		policyLoading = true;
		try {
			const p = await api.getBucketPolicy(name);
			if (policyOf !== name) return;
			policy = savedPolicy = p ? pretty(p) : '';
		} catch (e) {
			if (policyOf === name) policyError = errorText(e);
		} finally {
			if (policyOf === name) policyLoading = false;
		}
	}

	function publicReadTemplate() {
		policy = JSON.stringify(
			{
				Version: '2012-10-17',
				Statement: [
					{
						Sid: 'PublicReadGetObject',
						Effect: 'Allow',
						Principal: '*',
						Action: ['s3:GetObject'],
						Resource: [`arn:aws:s3:::${policyOf}/*`]
					}
				]
			},
			null,
			2
		);
	}

	async function savePolicy() {
		const name = policyOf;
		if (!name) return;
		const empty = !policy.trim();
		if (!empty) {
			try {
				JSON.parse(policy);
			} catch (e) {
				policyError = `Geçersiz JSON: ${errorText(e)}`;
				return;
			}
		}
		const ok = await dialogs.confirm({
			title: empty ? `“${name}” politikası silinsin mi?` : `“${name}” politikası değiştirilsin mi?`,
			description: empty
				? 'Politikanın verdiği tüm erişimler kaldırılır.'
				: 'Politika bucket’a kimlerin erişebileceğini belirler. "Principal": "*" içeren bir kural herkese erişim açar.',
			confirmText: empty ? 'Sil' : 'Kaydet',
			destructive: true
		});
		if (!ok) return;
		saving = true;
		policyError = null;
		try {
			await api.putBucketPolicy(name, policy);
			savedPolicy = policy;
			toast.success(empty ? 'Politika silindi' : 'Politika kaydedildi');
		} catch (e) {
			policyError = errorText(e);
		} finally {
			saving = false;
		}
	}
</script>

<Dialog.Root bind:open={ui.buckets}>
	<Dialog.Content class="sm:max-w-2xl">
		{#if policyOf}
			<Dialog.Header>
				<Dialog.Title>Bucket Politikası</Dialog.Title>
				<Dialog.Description class="truncate">{policyOf} — boş bırakıp kaydetmek politikayı siler.</Dialog.Description>
			</Dialog.Header>
			{#if policyLoading}
				<div class="text-muted-foreground flex h-72 items-center justify-center gap-2 text-sm">
					<Loader2Icon class="size-4 animate-spin" /> Yükleniyor…
				</div>
			{:else}
				<Textarea
					bind:value={policy}
					class="h-72 resize-none font-mono text-xs"
					spellcheck={false}
					placeholder="Bu bucket için politika tanımlı değil."
					data-selectable
				/>
			{/if}
			{#if policyError}<p class="text-destructive text-sm break-words" data-selectable>{policyError}</p>{/if}
			<Dialog.Footer>
				<Button variant="ghost" class="sm:mr-auto" onclick={() => (policyOf = null)}><ArrowLeftIcon /> Bucket'lar</Button>
				<Button variant="outline" disabled={policyLoading} onclick={publicReadTemplate}>Herkese okuma şablonu</Button>
				<Button disabled={policyLoading || saving || policy === savedPolicy} onclick={savePolicy}>
					{#if saving}<Loader2Icon class="animate-spin" />{/if} Kaydet
				</Button>
			</Dialog.Footer>
		{:else}
			<Dialog.Header>
				<Dialog.Title>Bucket'lar</Dialog.Title>
				<Dialog.Description>Bu hesaptaki bucket'lar. Açılan bucket kayıtlı profili değiştirmez.</Dialog.Description>
			</Dialog.Header>

			<div class="flex items-center gap-2">
				<form class="flex flex-1 gap-2" onsubmit={openManual}>
					<Input bind:value={manual} class="h-8" placeholder="Ada göre aç" spellcheck={false} autocomplete="off" />
					<Button type="submit" size="sm" variant="outline" disabled={!manual.trim() || !!ui.busy}>Aç</Button>
				</form>
				<Button size="sm" variant="ghost" onclick={load} disabled={loading}>
					{#if loading}<Loader2Icon class="animate-spin" />{:else}<RefreshCwIcon />{/if} Yenile
				</Button>
				<Button size="sm" onclick={create}><PlusIcon /> Yeni Bucket</Button>
			</div>

			<div class="h-72 overflow-auto rounded-md border">
				{#if error}
					<p class="text-destructive p-4 text-center text-sm break-words" data-selectable>{error}</p>
				{:else if buckets?.length}
					{#each buckets as b (b.name)}
						<div class="hover:bg-muted/50 grid grid-cols-[minmax(0,1fr)_9rem_auto] items-center gap-3 px-3 py-1.5 text-sm">
							<span class="flex min-w-0 items-center gap-2">
								<span class="truncate" title={b.name}>{b.name}</span>
								{#if b.name === current}<Badge variant="secondary">Açık</Badge>{/if}
							</span>
							<span class="text-muted-foreground text-xs tabular-nums">{formatDate(b.created)}</span>
							<span class="flex gap-1">
								<Button size="xs" variant="ghost" disabled={b.name === current || !!ui.busy} onclick={() => open(b.name)}>Aç</Button>
								<Button size="xs" variant="ghost" onclick={() => editPolicy(b.name)}>Politika</Button>
								<Button size="xs" variant="ghost" disabled={b.name === current} onclick={() => remove(b.name)}>Sil</Button>
							</span>
						</div>
					{/each}
				{:else}
					<p class="text-muted-foreground p-4 text-center text-sm">{loading ? 'Yükleniyor…' : 'Bucket bulunamadı.'}</p>
				{/if}
			</div>
		{/if}
	</Dialog.Content>
</Dialog.Root>
