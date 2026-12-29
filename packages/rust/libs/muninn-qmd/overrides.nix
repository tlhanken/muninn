{lib, ...}: {
  build.fileset = lib.fileset.unions [
    ./src/bridge.mjs
  ];
}
