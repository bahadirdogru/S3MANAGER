// User-facing file operations shared by the toolbar, context menu and shortcuts.
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import { revealItemInDir } from '@tauri-apps/plugin-opener';
import { toast } from 'svelte-sonner';
import { api, errorText, type Item, type ObjectVersion, type Profile } from '#lib/api.js';
import { toPrefix, uniqueCopyName, versionFileName } from '#lib/format.js';
import { dialogs, nameValidator } from '#lib/stores/dialogs.svelte.js';
import { explorer } from '#lib/stores/explorer.svelte.js';
import { session } from '#lib/stores/session.svelte.js';
import { transfers } from '#lib/stores/transfers.svelte.js';
import { ui } from '#lib/stores/ui.svelte.js';

function guard(label: string): boolean {
	if (ui.busy) {
		toast.warning(`Başka bir işlem devam ediyor: ${ui.busy}`);
		return false;
	}
	ui.busy = label;
	return true;
}

async function stage(paths: string[]) {
	if (!paths.length) return;
	try {
		const reqs = await api.expandUpload(paths, explorer.prefix);
		if (!reqs.length) return toast.info('Yüklenecek dosya bulunamadı');
		ui.upload = reqs;
	} catch (e) {
		toast.error(errorText(e));
	}
}

export async function pickUploadFiles() {
	const picked = await openDialog({ multiple: true, directory: false, title: 'Yüklenecek dosyaları seçin' });
	if (picked) await stage(Array.isArray(picked) ? picked : [picked]);
}

export async function pickUploadFolder() {
	const picked = await openDialog({ multiple: true, directory: true, title: 'Yüklenecek klasörü seçin' });
	if (picked) await stage(Array.isArray(picked) ? picked : [picked]);
}

export const uploadDropped = stage;

export async function download(items: Item[] = explorer.selectedItems) {
	if (!items.length) return toast.info('İndirilecek öğe seçilmedi');
	const dest = await openDialog({ directory: true, title: 'İndirme klasörünü seçin' });
	if (!dest || Array.isArray(dest)) return;
	try {
		const events = await api.startDownload(items, dest);
		if (!events.length) return toast.info('Klasör boş');
		transfers.add(events);
	} catch (e) {
		toast.error(errorText(e));
	}
}

/** Packs the selection into a single ZIP file chosen by the user. */
export async function downloadZip(items: Item[] = explorer.selectedItems) {
	if (!items.length) return toast.info('İndirilecek öğe seçilmedi');
	const name = items.length === 1 ? items[0].name : (session.credentials?.bucket ?? 'dosyalar');
	const dest = await saveDialog({
		title: 'ZIP dosyasını kaydedin',
		defaultPath: `${name}.zip`,
		filters: [{ name: 'ZIP arşivi', extensions: ['zip'] }]
	});
	if (!dest) return;
	const t = toast.loading('Dosyalar listeleniyor…');
	try {
		transfers.add([await api.startZipDownload(items, dest)]);
		toast.dismiss(t);
	} catch (e) {
		toast.error(errorText(e), { id: t });
	}
}

/** Saves the names of all files under a folder (default: the open one) as a text file. */
export async function exportList(prefix: string = explorer.prefix) {
	const dest = await saveDialog({
		title: 'Dosya listesini kaydedin',
		defaultPath: 'list.txt',
		filters: [{ name: 'Metin dosyası', extensions: ['txt'] }]
	});
	if (!dest) return;
	const t = toast.loading('Liste hazırlanıyor…');
	try {
		const n = await api.exportList(prefix, dest);
		if (!n) return toast.info('Klasör boş, liste oluşturulmadı', { id: t });
		toast.success(`${n} dosya listelendi`, {
			id: t,
			action: { label: 'Klasörde göster', onClick: () => void revealItemInDir(dest) }
		});
	} catch (e) {
		toast.error(errorText(e), { id: t });
	}
}

export function versions(item: Item | undefined = explorer.selectedItems[0]) {
	if (item?.kind === 'file') ui.versions = item;
}

export async function downloadVersion(item: Item, version: ObjectVersion) {
	const dest = await saveDialog({
		title: 'Sürümü kaydedin',
		defaultPath: version.latest ? item.name : versionFileName(item.name, version.id)
	});
	if (!dest) return;
	try {
		transfers.add([await api.downloadVersion(item.path, version.id, version.size, dest)]);
		toast.success('İndirme başladı');
	} catch (e) {
		toast.error(errorText(e));
	}
}

export async function newFolder() {
	const name = await dialogs.prompt({
		title: 'Yeni Klasör',
		label: 'Klasör adı',
		confirmText: 'Oluştur',
		validate: nameValidator
	});
	if (!name) return;
	try {
		await api.createFolder(`${explorer.prefix}${name}/`);
		toast.success(`“${name}” oluşturuldu`);
		await explorer.refresh();
	} catch (e) {
		toast.error(errorText(e));
	}
}

export async function remove(items: Item[] = explorer.selectedItems) {
	if (!items.length) return;
	const folders = items.filter((i) => i.kind === 'folder').length;
	const ok = await dialogs.confirm({
		title: items.length === 1 ? `“${items[0].name}” silinsin mi?` : `${items.length} öğe silinsin mi?`,
		description:
			(folders ? 'Klasörler içindeki tüm dosyalarla birlikte silinir.\n' : '') + 'Bu işlem geri alınamaz.',
		confirmText: 'Sil',
		destructive: true
	});
	if (!ok || !guard('Silme')) return;
	const t = toast.loading('Siliniyor…');
	try {
		const n = await api.deleteItems(items);
		toast.success(`${n} nesne silindi`, { id: t });
		explorer.invalidate(explorer.prefix);
		await explorer.refresh();
	} catch (e) {
		toast.error(errorText(e), { id: t });
	} finally {
		ui.busy = null;
	}
}

export async function rename(item: Item | undefined = explorer.selectedItems[0]) {
	if (!item) return;
	if (explorer.selectedItems.length > 1) return toast.info('Yeniden adlandırmak için tek öğe seçin');
	const name = await dialogs.prompt({
		title: 'Yeniden Adlandır',
		label: 'Yeni ad',
		value: item.name,
		confirmText: 'Kaydet',
		validate: (v) =>
			nameValidator(v) ??
			(v.trim() !== item.name && explorer.items.some((i) => i.name === v.trim()) ? 'Bu adda bir öğe zaten var' : null)
	});
	if (!name || name === item.name || !guard('Yeniden adlandırma')) return;
	const t = toast.loading(`Yeniden adlandırılıyor: ${item.name}`);
	try {
		await api.renameItem(item, name);
		toast.success(`“${name}” olarak adlandırıldı`, { id: t });
		explorer.invalidate(explorer.prefix);
		await explorer.refresh();
	} catch (e) {
		toast.error(errorText(e), { id: t });
	} finally {
		ui.busy = null;
	}
}

async function transferWithin(kind: 'copy' | 'move', items: Item[]) {
	if (!items.length) return toast.info(kind === 'copy' ? 'Kopyalanacak öğe seçilmedi' : 'Taşınacak öğe seçilmedi');
	const input = await dialogs.prompt({
		title: kind === 'copy' ? 'Kopyala — Hedef Klasör' : 'Taşı — Hedef Klasör',
		label: 'Hedef klasör yolu',
		description:
			kind === 'copy'
				? 'Seçili öğeler bu klasöre kopyalanır. Boş bırakırsanız mevcut klasör kullanılır.'
				: 'Seçili öğeler bu klasöre taşınır.',
		value: explorer.prefix,
		placeholder: 'örn. yedek/2026/',
		confirmText: kind === 'copy' ? 'Kopyala' : 'Taşı'
	});
	if (input === null) return;
	const dest = toPrefix(input) || explorer.prefix;
	if (kind === 'move' && dest === explorer.prefix) return toast.info('Hedef mevcut klasörle aynı');
	if (!guard(kind === 'copy' ? 'Kopyalama' : 'Taşıma')) return;

	const verb = kind === 'copy' ? 'Kopyalanıyor' : 'Taşınıyor';
	const existing = new Set(explorer.items.map((i) => i.name));
	const t = toast.loading(`${verb}…`);
	let done = 0;
	try {
		for (const item of items) {
			toast.loading(`${verb} (${done + 1}/${items.length}): ${item.name}`, { id: t });
			// Copying into the same folder gets a "(kopya n)" name.
			const sameFolder = dest === explorer.prefix;
			const name = kind === 'copy' && sameFolder ? uniqueCopyName(item.name, existing) : item.name;
			existing.add(name);
			const target = item.kind === 'folder' ? `${dest}${name}/` : `${dest}${name}`;
			if (kind === 'copy') await api.copyItem(item, target);
			else await api.moveItem(item, target);
			done++;
		}
		toast.success(`${done} öğe ${kind === 'copy' ? 'kopyalandı' : 'taşındı'}`, { id: t });
	} catch (e) {
		toast.error(`${done}/${items.length} tamamlandı — ${errorText(e)}`, { id: t });
	} finally {
		ui.busy = null;
		explorer.invalidate(dest);
		explorer.invalidate(explorer.prefix);
		await explorer.refresh();
	}
}

export const copyTo = (items: Item[] = explorer.selectedItems) => transferWithin('copy', items);
export const moveTo = (items: Item[] = explorer.selectedItems) => transferWithin('move', items);

export function share(item: Item | undefined = explorer.selectedItems[0], days: 3 | 7 = 3) {
	if (item?.kind === 'file') ui.share = { item, days };
}

export function properties(item: Item | undefined = explorer.selectedItems[0]) {
	if (item?.kind === 'file') ui.properties = item;
}

/** Switches to another saved profile. Running transfers stay on their own connection. */
export async function switchProfile(p: Profile) {
	// A copy/move/delete batch sends one command per item to whatever is connected.
	if (!guard('Bağlantı değiştirme')) return false;
	const t = toast.loading(`Bağlanılıyor: ${p.name}`);
	try {
		await session.switchTo(p);
		toast.success(`${p.name} bağlandı`, { id: t });
		return true;
	} catch (e) {
		toast.error(`${p.name}: ${errorText(e)}`, { id: t });
		return false;
	} finally {
		ui.busy = null;
	}
}

export async function openBucket(bucket: string) {
	if (!guard('Bucket açma')) return false;
	const t = toast.loading(`Açılıyor: ${bucket}`);
	try {
		await session.openBucket(bucket);
		toast.success(`${bucket} açıldı`, { id: t });
		return true;
	} catch (e) {
		toast.error(`${bucket}: ${errorText(e)}`, { id: t });
		return false;
	} finally {
		ui.busy = null;
	}
}

/** Returns to the login screen, optionally with an empty form for a new profile. */
export async function disconnect({ newProfile = false } = {}) {
	if (ui.busy) return toast.warning(`Başka bir işlem devam ediyor: ${ui.busy}`);
	if (
		transfers.active.length &&
		!(await dialogs.confirm({
			title: 'Bağlantı kesilsin mi?',
			description: `${transfers.active.length} aktif transfer iptal edilecek.`,
			confirmText: 'Bağlantıyı kes',
			destructive: true
		}))
	)
		return;
	ui.settings = false;
	session.addingProfile = newProfile;
	await session.disconnect();
}

export async function deleteProfile(name: string) {
	const ok = await dialogs.confirm({
		title: `“${name}” profili silinsin mi?`,
		description: 'Kayıtlı bağlantı bilgileri silinir. Bucket ve dosyalar etkilenmez. Bu işlem geri alınamaz.',
		confirmText: 'Sil',
		destructive: true
	});
	if (!ok) return;
	try {
		await session.deleteProfile(name);
		toast.success(`“${name}” profili silindi`);
	} catch (e) {
		toast.error(errorText(e));
	}
}
