# The plugin as a Python package. It needs the Python of Hermes, because it is loaded into Hermes.
{
  lib,
  python,
  # A JSON file with settings, which count unless the home of Hermes has others.
  settings ? null,
}:
python.pkgs.buildPythonPackage {
  pname = "muninn-hermes";
  version = "0.2.0";
  pyproject = true;
  src = lib.fileset.toSource {
    root = ../integrations/hermes;
    fileset = lib.fileset.unions [../integrations/hermes/pyproject.toml ../integrations/hermes/muninn];
  };
  build-system = [python.pkgs.setuptools];
  postPatch = lib.optionalString (settings != null) "cp ${settings} muninn/defaults.json";
}
