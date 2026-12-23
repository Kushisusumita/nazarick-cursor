const api = globalThis.browser ?? chrome;
const list = document.querySelector('.sizes');

document.documentElement.lang = api.i18n.getUILanguage();
document.querySelector('legend').textContent = api.i18n.getMessage('size');

api.storage.local.get({ size: 32 }).then(saved => {
  for (const size of [32, 48, 64, 96]) {
    const label = document.createElement('label');
    const input = Object.assign(document.createElement('input'), { type: 'radio', name: 'size', value: size, checked: size === saved.size });
    const image = Object.assign(document.createElement('img'), { src: `cursors/zoom-in-${size}.png`, alt: '' });
    input.addEventListener('change', () => api.storage.local.set({ size }));
    label.append(input, image, String(size));
    list.append(label);
  }
});
