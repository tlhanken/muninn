{lib, ...}: {
  test.fileset = lib.fileset.unions [
    ./golden
    ./golden-100
  ];
}
