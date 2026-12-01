# GitHub Pages yayını

Bu klasör tanıtım sitesini içerir. GitHub Pages, Jekyll ile derleyip yayınlar. Bu dosya sitede sayfa olmaz (`_config.yml` → `exclude`).

## İlk kurulum (bir kez)

1. GitHub repo → **Settings** → **Pages**
2. **Build and deployment** → Source: **Deploy from a branch**
3. Branch: `main`, Folder: **`/docs`**
4. Save — site birkaç dakika içinde yayında olur

**URL:** https://s3manager.bahadirdogru.com/

Özel domain: `docs/CNAME` dosyasında tanımlı. GitHub Pages ayarlarında **Custom domain** alanına aynı adresi girin.

## Yapı

- `index.html` — tek sayfa (`landing` düzeni)
- `_config.yml` — başlık, menü, sürüm
- `_layouts/`, `_includes/`, `_data/family.yml`, `assets/css/theme.css`, `assets/js/`, `assets/fonts/`, `assets/images/`, `search.json` — bahadirdogru.com ailesinin ortak teması; tüm depolarda aynıdır, burada değiştirmeyin
- `assets/css/site.css` — yalnızca bu siteye özel kurallar

Site dışarıdan betik, font, görsel ya da API isteği yüklemez.

## Yerel önizleme

Jekyll gerekir (GitHub Pages sürümü 3.10):

```bash
jekyll serve -s docs -d /tmp/s3manager-site
```

## Sürüm

Rozetteki ve indirme tablosundaki sürüm `_config.yml` içindeki `version` değeridir; yeni sürüm yayınlanınca güncelleyin.

## Ekran görüntüleri

`docs/screenshots/` 1280×800 @2x (2560×1600) görüntülerdir: koyu ve açık tema ana pencere, önizleme paneli ve Ayarlar → Bakım diyaloğu (`main-dark.png`, `main-light.png`, `preview.png`, `settings.png`). Örnek bucket verisiyle çekilir; gerçek bucket adı veya anahtar görünmemelidir.

## İndirme tablosu

Kullanıcıya dönük platform/DMG tablosu `docs/index.html` içindedir (README Releases bölümü ile senkron tutulmalı). macOS için arm64 ve Intel x86_64 satırları ayrı gösterilir (Tauri sürümlerinde minimum macOS 10.15).
