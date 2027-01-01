{lib, ...}: {
  test.fileset = lib.fileset.unions [
    ./golden
    ./golden-100
    ./golden-dreams
    ./golden-dreams-practice
    ./golden-hard
    ./golden-hard-practice
    ./golden-practice
  ];
}
