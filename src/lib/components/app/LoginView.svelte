<script lang="ts">
	import { toast } from 'svelte-sonner';
	import CloudIcon from '@lucide/svelte/icons/cloud';
	import Loader2Icon from '@lucide/svelte/icons/loader-2';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { errorText, type AuthMode, type Credentials, type SseMode } from '#lib/api.js';
	import { BUCKET_NAME, BUCKET_NAME_HINT, DO_REGIONS } from '#lib/format.js';
	import { session } from '#lib/stores/session.svelte.js';
	import ThemeToggle from './ThemeToggle.svelte';

	// Profile names cannot contain control characters, so this never collides.
	const NEW = '\u0001new';
	const saved = session.addingProfile ? null : session.credentials;
	const isDo = (endpoint: string) => /\.digitaloceanspaces\.com\/?$/.test(endpoint);
	const providerOf = (c: Credentials | null) => (c && !isDo(c.endpoint) ? 'custom' : 'do');

	/** Saved profile the form was filled from. */
	let selected = $state(saved ? (session.profile ?? NEW) : NEW);
	let name = $state(saved ? (session.profile ?? '') : '');
	let provider = $state<'do' | 'custom'>(providerOf(saved));
	let auth = $state<AuthMode>(saved?.auth ?? 'keys');
	let key = $state(saved?.key ?? '');
	let secret = $state(saved?.secret ?? '');
	let region = $state(saved?.region ?? 'nyc3');
	let endpoint = $state(saved?.endpoint ?? '');
	let bucket = $state(saved?.bucket ?? '');
	let pathStyle = $state(saved?.pathStyle ?? false);
	let sse = $state<SseMode>(saved?.sse ?? 'none');
	let sseKey = $state(saved?.sseKey ?? '');
	let publicUrl = $state(saved?.publicUrl ?? '');
	let remember = $state(true);
	let busy = $state(false);
	let error = $state<string | null>(session.bootError);

	const overwrites = $derived(name.trim() !== '' && session.profiles.some((p) => p.name === name.trim()));

	function fill(profileName: string) {
		const c = session.profiles.find((p) => p.name === profileName)?.credentials ?? null;
		name = c ? profileName : '';
		provider = providerOf(c);
		auth = c?.auth ?? 'keys';
		key = c?.key ?? '';
		secret = c?.secret ?? '';
		region = c?.region ?? 'nyc3';
		endpoint = c?.endpoint ?? '';
		bucket = c?.bucket ?? '';
		pathStyle = c?.pathStyle ?? false;
		sse = c?.sse ?? 'none';
		sseKey = c?.sseKey ?? '';
		publicUrl = c?.publicUrl ?? '';
		error = null;
	}

	const AUTH: Record<AuthMode, string> = {
		keys: 'Anahtar çifti',
		iam: 'AWS kimlik zinciri (IAM rolü, ~/.aws, ortam)',
		anonymous: 'Anonim (herkese açık bucket)'
	};

	const SSE: Record<SseMode, string> = {
		none: 'Bucket varsayılanı',
		s3: 'SSE-S3 (anahtarı servis yönetir)',
		kms: 'SSE-KMS',
		customer: 'SSE-C (anahtar sizde)'
	};

	const effectiveEndpoint = $derived(
		provider === 'do' ? `https://${region}.digitaloceanspaces.com` : endpoint.trim()
	);

	function validate(): string | null {
		if (auth === 'keys' && !key.trim()) return 'Access key boş olamaz';
		if (auth === 'keys' && !secret.trim()) return 'Secret key boş olamaz';
		if (!BUCKET_NAME.test(bucket.trim())) return BUCKET_NAME_HINT;
		if (!/^https?:\/\//.test(effectiveEndpoint)) return 'Endpoint http:// veya https:// ile başlamalı';
		if (!region.trim()) return 'Bölge boş olamaz';
		if (sse === 'customer' && !sseKey.trim()) return 'SSE-C anahtarı boş olamaz';
		const template = publicUrl.trim();
		if (template && !(/^https?:\/\//.test(template) && template.includes('{key}')))
			return 'Public link şablonu http(s):// ile başlamalı ve {key} içermeli';
		return null;
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		error = validate();
		if (error) return;
		busy = true;
		try {
			await session.connect(
				{
					auth,
					key: auth === 'keys' ? key.trim() : '',
					secret: auth === 'keys' ? secret.trim() : '',
					region: region.trim(),
					endpoint: effectiveEndpoint,
					bucket: bucket.trim(),
					pathStyle: provider === 'custom' && pathStyle,
					sse,
					sseKey: sse === 'kms' || sse === 'customer' ? sseKey.trim() : '',
					publicUrl: publicUrl.trim()
				},
				remember,
				name.trim() || null
			);
			toast.success(`${session.profile ?? bucket} bağlandı`);
		} catch (err) {
			error = errorText(err);
		} finally {
			busy = false;
		}
	}
</script>

<!-- `my-auto` centres the card but, unlike grid centring, keeps its top reachable when it overflows. -->
<div class="relative flex h-full flex-col items-center overflow-auto p-6">
	<div class="absolute top-4 right-4"><ThemeToggle /></div>
	<Card.Root class="my-auto w-full max-w-md shrink-0">
		<Card.Header>
			<div class="bg-primary/15 text-primary mb-2 grid size-11 place-items-center rounded-xl">
				<CloudIcon class="size-6" />
			</div>
			<Card.Title class="text-xl">S3MANAGER</Card.Title>
			<Card.Description>DigitalOcean Spaces veya S3 uyumlu depoya bağlanın.</Card.Description>
		</Card.Header>
		<Card.Content>
			<form id="login" class="grid gap-4" onsubmit={submit}>
				{#if session.profiles.length}
					<div class="grid gap-2">
						<Label>Kayıtlı bağlantı</Label>
						<Select.Root type="single" bind:value={selected} onValueChange={fill}>
							<Select.Trigger class="w-full">{selected === NEW ? 'Yeni bağlantı' : selected}</Select.Trigger>
							<Select.Content>
								<Select.Item value={NEW} label="Yeni bağlantı" />
								{#each session.profiles as p (p.name)}
									<Select.Item value={p.name} label={p.name} />
								{/each}
							</Select.Content>
						</Select.Root>
					</div>
				{/if}

				<div class="grid gap-2">
					<Label>Sağlayıcı</Label>
					<Select.Root type="single" bind:value={provider}>
						<Select.Trigger class="w-full">
							{provider === 'do' ? 'DigitalOcean Spaces' : 'Diğer S3 uyumlu (AWS, MinIO, R2…)'}
						</Select.Trigger>
						<Select.Content>
							<Select.Item value="do" label="DigitalOcean Spaces" />
							<Select.Item value="custom" label="Diğer S3 uyumlu (AWS, MinIO, R2…)" />
						</Select.Content>
					</Select.Root>
				</div>

				{#if provider === 'do'}
					<div class="grid gap-2">
						<Label>Bölge</Label>
						<Select.Root type="single" bind:value={region}>
							<Select.Trigger class="w-full">{region}</Select.Trigger>
							<Select.Content>
								{#each DO_REGIONS as r (r)}
									<Select.Item value={r} label={r} />
								{/each}
							</Select.Content>
						</Select.Root>
						<p class="text-muted-foreground text-xs">{effectiveEndpoint}</p>
					</div>
				{:else}
					<div class="grid grid-cols-[1fr_8rem] gap-2">
						<div class="grid gap-2">
							<Label for="endpoint">Endpoint</Label>
							<Input id="endpoint" bind:value={endpoint} placeholder="https://s3.eu-central-1.amazonaws.com" />
						</div>
						<div class="grid gap-2">
							<Label for="region">Bölge</Label>
							<Input id="region" bind:value={region} placeholder="us-east-1" />
						</div>
					</div>
					<label class="flex items-center justify-between gap-3 text-sm">
						<span>Path-style adresleme <span class="text-muted-foreground">(MinIO vb.)</span></span>
						<Switch bind:checked={pathStyle} />
					</label>
				{/if}

				<div class="grid gap-2">
					<Label for="bucket">Bucket</Label>
					<Input id="bucket" bind:value={bucket} autocomplete="off" spellcheck={false} />
				</div>
				<div class="grid gap-2">
					<Label>Kimlik doğrulama</Label>
					<Select.Root type="single" bind:value={auth}>
						<Select.Trigger class="w-full">{AUTH[auth]}</Select.Trigger>
						<Select.Content>
							{#each Object.entries(AUTH) as [value, label] (value)}
								<Select.Item {value} {label} />
							{/each}
						</Select.Content>
					</Select.Root>
				</div>
				{#if auth === 'keys'}
					<div class="grid gap-2">
						<Label for="key">Access key</Label>
						<Input id="key" bind:value={key} autocomplete="off" spellcheck={false} />
					</div>
					<div class="grid gap-2">
						<Label for="secret">Secret key</Label>
						<Input id="secret" type="password" bind:value={secret} autocomplete="off" />
					</div>
				{:else if auth === 'iam'}
					<p class="text-muted-foreground text-xs">
						Kimlik bu bilgisayardaki AWS ayarlarından alınır ve yukarıdaki endpoint’e gönderilir. Yalnızca güvendiğiniz
						endpoint ile kullanın.
					</p>
				{:else}
					<p class="text-muted-foreground text-xs">
						İstekler imzasız gönderilir. Bölge, bucket’ın bölgesiyle aynı olmalı; genellikle yalnızca okuma yapılabilir.
					</p>
				{/if}

				<details class="rounded-md border p-3 text-sm" open={sse !== 'none' || !!publicUrl}>
					<summary class="cursor-pointer">Gelişmiş</summary>
					<div class="grid gap-4 pt-3">
						<div class="grid gap-2">
							<Label>Yazılan dosyaların şifrelemesi</Label>
							<Select.Root type="single" bind:value={sse} onValueChange={() => (sseKey = '')}>
								<Select.Trigger class="w-full">{SSE[sse]}</Select.Trigger>
								<Select.Content>
									{#each Object.entries(SSE) as [value, label] (value)}
										<Select.Item {value} {label} />
									{/each}
								</Select.Content>
							</Select.Root>
						</div>
						{#if sse === 'kms'}
							<div class="grid gap-2">
								<Label for="kms">KMS anahtar kimliği</Label>
								<Input id="kms" bind:value={sseKey} placeholder="Boş bırakılırsa varsayılan anahtar" spellcheck={false} />
							</div>
						{:else if sse === 'customer'}
							<div class="grid gap-2">
								<Label for="ssec">SSE-C anahtarı</Label>
								<Input id="ssec" type="password" bind:value={sseKey} autocomplete="off" placeholder="32 karakter veya base64" />
								<p class="text-muted-foreground text-xs">
									Anahtar kaybolursa dosyalar okunamaz. Paylaşım linkleri şifreli dosyalarda çalışmaz. Bilgiler kaydedilirse
									anahtar config.ini içinde düz metin durur.
								</p>
							</div>
						{/if}
						<div class="grid gap-2">
							<Label for="public-url">Public link şablonu</Label>
							<Input id="public-url" bind:value={publicUrl} placeholder={'https://cdn.example.com/{key}'} spellcheck={false} />
							<p class="text-muted-foreground text-xs">
								CDN veya özel domain için. {'{key}'} dosya yolu, {'{bucket}'} bucket adı olur. Boşsa endpoint adresi kullanılır.
							</p>
						</div>
					</div>
				</details>

				<label class="flex items-center gap-2 text-sm">
					<Checkbox bind:checked={remember} />
					Bilgileri kaydet <span class="text-muted-foreground">(~/.s3manager/config.ini)</span>
				</label>
				{#if remember}
					<div class="grid gap-2">
						<Label for="profile">Profil adı</Label>
						<Input id="profile" bind:value={name} placeholder="Boş bırakılırsa bucket adı" maxlength={40} autocomplete="off" />
						{#if overwrites}
							<p class="text-muted-foreground text-xs">Bu adla kayıtlı profil güncellenecek.</p>
						{/if}
					</div>
				{/if}

				{#if error}
					<p class="text-destructive text-sm" data-selectable>{error}</p>
				{/if}
			</form>
		</Card.Content>
		<Card.Footer>
			<Button type="submit" form="login" class="w-full" disabled={busy}>
				{#if busy}<Loader2Icon class="animate-spin" />{/if}
				Bağlan
			</Button>
		</Card.Footer>
	</Card.Root>
</div>
