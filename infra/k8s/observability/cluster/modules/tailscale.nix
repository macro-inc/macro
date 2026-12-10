# The Tailscale Kubernetes operator, in its own `tailscale` application and
# namespace: it joins a tailnet (`macro.tailscale.tailnet`) and puts a
# proxy pod on it for every Service annotated `tailscale.com/expose`. Today
# that is one, Forgejo's SSH Service (modules/forgejo.nix): Git over SSH is
# reachable only over the tailnet, whose policy lets its members reach only
# that, on port 22 (../aws/tailnet/policy.hujson, README "Tailnet").
#
# - The operator signs in with an OAuth client of the tailnet (scopes
#   Devices Core and Auth Keys, write, tag `tag:k8s-operator`), copied from
#   Secrets Manager (`oauthSecret`, made by ../aws, filled by hand) into the
#   Secret `operator-oauth` the chart reads. It makes each proxy's auth key
#   with it, tagged as the Service's `tailscale.com/tags` asks.
# - Each proxy is a StatefulSet the operator makes here (`ts-<service>-*`),
#   labelled `tailscale.com/parent-resource` and `-ns` with its Service. It
#   keeps its node key in a Secret here, so its tailnet address survives
#   restarts; that address is the DNS record ../aws makes. It forwards what
#   reaches that address to the Service's cluster IP and masquerades it:
#   Forgejo sees the proxy pod's address, not the client's.
# - The proxies need kernel networking: a privileged init container turns
#   on IP forwarding and the proxy itself is privileged (NET_ADMIN,
#   iptables). So the namespace is Pod Security `privileged`, and holds
#   nothing else.
# - No API server proxy, no IngressClass, no Connector: only Services.
{
  charts,
  config,
  lib,
  ...
}:
let
  cfg = config.macro.tailscale;
  cluster = config.macro.cluster;
  workload = import ./lib/workload.nix { inherit lib; };
  inherit (cfg) namespace;

  # Anywhere but the VPC, the Service range and link-local.
  internet = [
    {
      ipBlock = {
        cidr = "0.0.0.0/0";
        except = cfg.privateCidrs;
      };
    }
  ];
in
{
  options.macro.tailscale = with lib; {
    tailnet = mkOption {
      type = types.str;
      description = ''
        The tailnet's DNS name (../aws settings `tailnet.name`). The OAuth
        client in `oauthSecret` decides which tailnet the operator joins;
        this names it in alerts and docs.
      '';
    };
    namespace = mkOption {
      type = types.str;
      default = "tailscale";
      description = "Namespace of the operator and its proxies.";
    };
    oauthSecret = mkOption {
      type = types.str;
      description = ''
        Secrets Manager secret (JSON `{"client_id": ..., "client_secret": ...}`):
        the operator's OAuth client (../aws `tailnet.operatorSecret`).
      '';
    };
    operatorTag = mkOption {
      type = types.str;
      default = "tag:k8s-operator";
      description = "Tag of the operator's own node, which owns the proxies' tags in the tailnet policy.";
    };
    privateCidrs = mkOption {
      type = types.listOf types.str;
      default = config.macro.forgejoRunners.privateCidrs;
      description = "Addresses the proxies' internet rules leave out: the VPC, the Service range, link-local.";
    };
    image = {
      tag = mkOption {
        type = types.str;
        default = "v1.106.4";
        description = "Tailscale version of the operator and proxy images (the chart's appVersion).";
      };
      operatorDigest = mkOption {
        type = types.str;
        default = "sha256:0851bb0029d3bdf9f94ce94f7f407ab12a5392630effb39a7158d1b63dfcf78a";
        description = "Digest of `docker.io/tailscale/k8s-operator:<tag>`.";
      };
      proxyDigest = mkOption {
        type = types.str;
        default = "sha256:f35eb2bb8142b452a8f3bd04b163406200c3a28cb11437b539efdec9bad23a9c";
        description = "Digest of `docker.io/tailscale/tailscale:<tag>`.";
      };
    };
    # Proxies by the Service they expose, for other modules' NetworkPolicies.
    proxyPeer = mkOption {
      type = types.functionTo (types.functionTo types.attrs);
      readOnly = true;
      default = svcNamespace: svcName: {
        namespaceSelector.matchLabels."kubernetes.io/metadata.name" = namespace;
        podSelector.matchLabels = {
          "tailscale.com/managed" = "true";
          "tailscale.com/parent-resource" = svcName;
          "tailscale.com/parent-resource-ns" = svcNamespace;
          "tailscale.com/parent-resource-type" = "svc";
        };
      };
      description = "NetworkPolicy peer: the proxy pods of the Service `<namespace>/<name>`.";
    };
    egress = mkOption {
      type = types.listOf types.attrs;
      default = [ ];
      description = "Extra egress rules for the proxies: each exposed Service's pods and ports.";
    };
  };

  config.applications.tailscale = {
    inherit namespace;
    createNamespace = true;
    # Synced by hand, like `forgejo`: a merge changes nothing until someone
    # syncs it (README "Tailscale").
    syncPolicy.autoSync.enable = lib.mkForce false;

    helm.releases.tailscale-operator = {
      chart = charts.tailscale.tailscale-operator;
      values = {
        # The Secret `operator-oauth`, from the ExternalSecret below.
        oauth = { };
        installCRDs = true;
        operatorConfig = {
          defaultTags = [ cfg.operatorTag ];
          image = {
            inherit (cfg.image) tag;
            digest = cfg.image.operatorDigest;
            pullPolicy = "IfNotPresent";
          };
          hostname = "${cluster.name}-k8s-operator";
          resources = {
            requests = {
              cpu = "50m";
              memory = "128Mi";
            };
            limits.memory = "512Mi";
          };
          # The image runs as root and tsnet writes its log config under
          # $HOME; it needs no capability.
          podSecurityContext.seccompProfile.type = "RuntimeDefault";
          securityContext = {
            allowPrivilegeEscalation = false;
            capabilities.drop = [ "ALL" ];
          };
        };
        ingressClass.enabled = false;
        proxyConfig = {
          image = {
            inherit (cfg.image) tag;
            digest = cfg.image.proxyDigest;
          };
          # A Service without `tailscale.com/tags` gets the chart's
          # `tag:k8s`, which the tailnet policy gives no owner: its proxy
          # can't join. Every exposed Service names its tag.
        };
        apiServerProxyConfig.mode = "false";
      };
    };

    yamls = [
      # The chart reads `client_id` and `client_secret` from `operator-oauth`.
      (workload.externalSecret cluster {
        name = "operator-oauth";
        remote = {
          client_id = {
            key = cfg.oauthSecret;
            property = "client_id";
          };
          client_secret = {
            key = cfg.oauthSecret;
            property = "client_secret";
          };
        };
      })
    ];

    resources = {
      namespaces.${namespace}.metadata.labels = {
        "pod-security.kubernetes.io/enforce" = "privileged";
        "pod-security.kubernetes.io/warn" = "privileged";
        "pod-security.kubernetes.io/audit" = "privileged";
      };

      networkPolicies = {
        # Nothing comes in: peers reach the proxies over WireGuard sessions
        # the proxies open (or through DERP), which return traffic allows.
        default-deny.spec = {
          podSelector = { };
          policyTypes = [
            "Ingress"
            "Egress"
          ];
        };

        # The operator and every proxy: the API server (EKS endpoints on
        # 443, 6443 on kind; the proxies keep their state in a Secret),
        # Tailscale's control plane and DERP relays (HTTPS, and HTTP for the
        # captive-portal check), STUN and WireGuard to peers (UDP, any port).
        tailnet.spec = {
          podSelector = { };
          policyTypes = [ "Egress" ];
          egress = [
            config.macro.networkPolicy.allowDns
            {
              ports = workload.tcpPorts [
                443
                6443
              ];
            }
            {
              to = internet;
              ports = workload.tcpPorts [ 80 ] ++ [ { protocol = "UDP"; } ];
            }
          ];
        };

        # Each proxy to the pods behind its Service (`egress`).
        proxies = lib.mkIf (cfg.egress != [ ]) {
          spec = {
            podSelector.matchLabels."tailscale.com/managed" = "true";
            policyTypes = [ "Egress" ];
            inherit (cfg) egress;
          };
        };
      };
    };
  };
}
