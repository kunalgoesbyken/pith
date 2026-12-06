const repo = 'https://github.com/kunalgoesbyken/pith';
const latest = `${repo}/releases/latest/download`;

export const links = {
  repo,
  download: `${latest}/pith.exe`,
  setup: `${latest}/pith-setup.exe`,
  deb: `${latest}/pith_amd64.deb`,
  appimage: `${latest}/pith-x86_64.AppImage`,
  install: `curl -fsSL ${latest}/install.sh | sh`,
  get: '#download',
  latest: `${repo}/releases/latest`,
  releases: `${repo}/releases`,
  linux: `${repo}/blob/master/docs/linux.md`,
  privacy: `${repo}/blob/master/docs/privacy.md`,
  codeSigning: '/code-signing',
  licence: `${repo}/blob/master/LICENSE`,
};
