import type { Configuration } from 'electron-builder';

const config: Configuration = {
  appId: 'dev.agenticator.desktop',
  productName: 'Agenticator',
  npmRebuild: false,
  asar: true,
  directories: { output: 'release' },
  files: ['dist/**', 'dist-electron/**', 'package.json'],
  electronFuses: {
    runAsNode: false,
    enableNodeOptionsEnvironmentVariable: false,
    enableNodeCliInspectArguments: process.env['AGT_E2E_BUILD'] === '1',
    enableEmbeddedAsarIntegrityValidation: true,
    onlyLoadAppFromAsar: true,
    grantFileProtocolExtraPrivileges: false,
  },
  linux: {
    target: ['AppImage', 'deb'],
    category: 'Development',
    maintainer: 'Agenticator',
    executableName: 'agenticator',
  },
  win: { target: ['nsis'] },
  nsis: { oneClick: false, perMachine: false },
};

export default config;
