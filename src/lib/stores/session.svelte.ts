import { setMode } from 'mode-watcher';
import { openUrl } from '@tauri-apps/plugin-opener';
import { toast } from 'svelte-sonner';
import { api, errorText, type Credentials, type Profile } from '#lib/api.js';
import { explorer } from './explorer.svelte.js';
import { updater } from './updater.svelte.js';

/** Connection + app-wide state. */
class Session {
	ready = $state(false);
	connected = $state(false);
	online = $state(true);
	credentials = $state<Credentials | null>(null);
	profiles = $state<Profile[]>([]);
	/** Saved profile behind the current connection, if it was remembered. */
	profile = $state<string | null>(null);
	/** Open the login form empty, to add another connection. */
	addingProfile = $state(false);
	version = $state('');
	configDir = $state('');
	theme = $state<'dark' | 'light'>('dark');
	/** Why the automatic connect with saved credentials failed, shown on the login screen. */
	bootError = $state<string | null>(null);
	#pingTimer: ReturnType<typeof setInterval> | null = null;

	async boot() {
		const s = await api.startup();
		this.credentials = s.credentials;
		this.profiles = s.profiles;
		this.profile = s.activeProfile;
		this.version = s.version;
		this.configDir = s.configDir;
		this.theme = s.theme;
		setMode(s.theme);
		// Saved credentials connect straight away.
		if (s.credentials) {
			try {
				await this.connect(s.credentials, false);
				this.profile = s.activeProfile;
			} catch (e) {
				this.bootError = errorText(e);
			}
		}
		this.ready = true;
		void this.#checkUpdate();
	}

	/** Startup update check; quiet on failure, respects "skip this version". */
	async #checkUpdate() {
		try {
			const u = await api.checkUpdate();
			if (!u.newer || u.dismissed) return;
			toast.info(`Yeni sürüm mevcut: v${u.latest}`, {
				description: `Kullandığınız sürüm: v${u.current}`,
				duration: 15_000,
				action: u.installable
					? { label: 'Güncelle', onClick: () => void updater.install(u) }
					: { label: 'İndir', onClick: () => void openUrl(u.url) },
				cancel: { label: 'Atla', onClick: () => void api.dismissUpdate(u.latest) }
			});
		} catch {
			// offline or rate-limited: try again next launch
		}
	}

	async connect(creds: Credentials, remember: boolean, profileName: string | null = null) {
		const result = await api.connect(creds, remember, profileName);
		this.profiles = result.profiles;
		this.profile = result.profile;
		this.addingProfile = false;
		this.credentials = creds;
		this.connected = true;
		this.online = true;
		explorer.reset();
		explorer.skipAcls = creds.auth === 'anonymous';
		void explorer.open('', { history: false });
		this.#startPing();
	}

	/** Connects to a saved profile; the current connection stays if this fails. */
	switchTo(p: Profile) {
		return this.connect(p.credentials, true, p.name);
	}

	/** Browses another bucket of the same account without changing saved profiles. */
	async openBucket(bucket: string) {
		if (!this.credentials) return;
		const creds = { ...this.credentials, bucket };
		await this.connect(creds, false);
		this.profile =
			this.profiles.find(
				(p) =>
					p.credentials.bucket === bucket &&
					p.credentials.auth === creds.auth &&
					p.credentials.endpoint === creds.endpoint &&
					p.credentials.key === creds.key
			)?.name ?? null;
	}

	async deleteProfile(name: string) {
		this.profiles = await api.deleteProfile(name);
		if (this.profile === name) this.profile = null;
	}

	async disconnect() {
		await api.disconnect();
		this.connected = false;
		explorer.reset();
		if (this.#pingTimer) clearInterval(this.#pingTimer);
	}

	/** Connection indicator: cheap HeadBucket every 60 s. */
	#startPing() {
		if (this.#pingTimer) clearInterval(this.#pingTimer);
		this.#pingTimer = setInterval(async () => {
			try {
				await api.ping();
				this.online = true;
			} catch {
				this.online = false;
			}
		}, 60_000);
	}

	async setTheme(theme: 'dark' | 'light') {
		this.theme = theme;
		setMode(theme);
		await api.saveTheme(theme).catch(() => {});
	}
}

export const session = new Session();
