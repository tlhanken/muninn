{lib, ...}: {
  test.fileset = lib.fileset.unions [
    ./golden
    ./golden-100
    ./golden-hard
    ./golden-hard-practice
    ./golden-practice
  ];
}
