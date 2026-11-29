import { openUrl } from '@tauri-apps/plugin-opener';
import { relaunch } from '@tauri-apps/plugin-process';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { toast } from 'svelte-sonner';
import { api, errorText, type UpdateInfo } from '#lib/api.js';
import { dialogs } from './dialogs.svelte.js';
import { transfers } from './transfers.svelte.js';
import { ui } from './ui.svelte.js';

const TOAST = 'app-update';
const CHECK_TIMEOUT_MS = 30_000;
/** How long cancelled transfers get to clean up their multipart uploads. */
const CLEANUP_WAIT_MS = 15_000;

/** Downloads a signed release, installs it and restarts the app. */
class Updater {
	phase = $state<'idle' | 'downloading' | 'installing'>('idle');
	/** Download progress; null while the size is unknown. */
	percent = $state<number | null>(null);

	async install(info: UpdateInfo) {
		if (this.phase !== 'idle') return;
		this.phase = 'downloading';
		this.percent = null;
		toast.loading('Güncelleme indiriliyor…', { id: TOAST, duration: Infinity });
		let update: Update | null = null;
		try {
			// The signature is verified against the key built into the app.
			update = await check({ timeout: CHECK_TIMEOUT_MS });
			if (!update) throw new Error('Bu platform için güncelleme paketi henüz yok');
			await this.#download(update);
			if (!(await this.#readyToRestart())) {
				toast.info('Güncelleme ertelendi', { id: TOAST, duration: 8000 });
				return;
			}
			this.phase = 'installing';
			toast.loading('Güncelleme kuruluyor…', { id: TOAST, duration: Infinity });
			await this.#stopTransfers();
			// On Windows this starts the installer and exits the app.
			await update.install();
			await relaunch();
		} catch (e) {
			toast.error(`Güncelleme yapılamadı: ${errorText(e)}`, {
				id: TOAST,
				duration: 20_000,
				action: { label: 'Sayfayı aç', onClick: () => void openUrl(info.url) }
			});
		} finally {
			this.phase = 'idle';
			void update?.close().catch(() => {});
		}
	}

	async #download(update: Update) {
		let total = 0;
		let received = 0;
		await update.download((e) => {
			if (e.event === 'Started') total = e.data.contentLength ?? 0;
			else if (e.event === 'Progress') {
				received += e.data.chunkLength;
				if (!total) return;
				const percent = Math.min(100, Math.floor((received / total) * 100));
				if (percent === this.percent) return;
				this.percent = percent;
				toast.loading(`Güncelleme indiriliyor… %${percent}`, { id: TOAST, duration: Infinity });
			}
		});
	}

	/** Restarting would cut off running work, so ask first. */
	async #readyToRestart() {
		if (ui.busy) {
			toast.warning(`Önce süren işlem bitmeli: ${ui.busy}`);
			return false;
		}
		const n = transfers.active.length;
		if (!n) return true;
		return dialogs.confirm({
			title: 'Güncelleme kurulsun mu?',
			description: `${n} aktif transfer iptal edilecek ve uygulama yeniden başlayacak.`,
			confirmText: 'Kur ve yeniden başlat',
			destructive: true
		});
	}

	async #stopTransfers() {
		await transfers.cancelAll();
		const deadline = Date.now() + CLEANUP_WAIT_MS;
		while (Date.now() < deadline && (await api.activeTransfers())) {
			await new Promise((r) => setTimeout(r, 200));
		}
	}
}

export const updater = new Updater();
