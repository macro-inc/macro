{
  # Published only as an OCI artifact; nix-kube-generators pulls `oci://`
  # repos with `helm pull <repo>/<chart>`.
  repo = "oci://code.forgejo.org/forgejo-helm";
  chart = "forgejo";
  version = "17.3.3";
  chartHash = "sha256-EIfComCckYi5/PljQbmoRabc7p/dWkW8Fguc1cr2iv0=";
}
