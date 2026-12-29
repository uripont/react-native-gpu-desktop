// Where the tools read from and build into. A checkout of the repository
// keeps everything inside itself. Installed as a dependency, node_modules is
// no place for build output: Hermes and glog go to a per-user cache, shared
// by every app, and the rest to the app's own .rngpu folder.
// package/tools/references.sh and package/shell/build.rs follow the same
// rule for Hermes and glog.
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const packageDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const hostDir = path.dirname(packageDir);
export const installed = hostDir.split(path.sep).includes('node_modules');

export const fromEnv = (name) => process.env[name] && path.resolve(process.env[name]);

// Hermes and glog, sources and builds.
export const references =
  fromEnv('RNGPU_REFERENCES_DIR') ??
  (installed ? path.join(os.homedir(), '.cache', 'rngpu') : path.join(hostDir, 'references'));

// An app's build output, when the host is installed in it.
export const appBuildDir = (root) => path.join(root, '.rngpu');

// The Fabric core's CMake build directory.
export const fabricBuildDir = (root) =>
  fromEnv('RNGPU_FABRIC_BUILD') ??
  (installed ? path.join(appBuildDir(root), 'fabric') : path.join(packageDir, 'fabric', 'build'));
