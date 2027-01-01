# WGRelay v0.3.0 for RouterOS 7.25+. See README.md for the paste block.
# Installs one standard WireGuard relay. Leaves peers, routes and keys alone.
# Requires an existing WAN list, a free 172.31.254.0/30, and a WAN route to the server.
# wgrServer accepts IPv4 or a DNS name. DNS is resolved once and pinned to IPv4.
{
    :global wgrServer
    :global wgrPort
    :global wgrClientPort
    :global wgrStorage
    :global wgrProfile
    :global wgrArch
    :global wgrJc

    :local wgrServerName [:tostr $wgrServer]
    :if (([:len $wgrServerName] = 0) || ([:len $wgrServerName] > 254) || !($wgrServerName ~ "^[A-Za-z0-9.-]+\$")) do={ :error "Set wgrServer to an IPv4 address or DNS name without a port or URL" }
    :local wgrIP [:toip $wgrServerName]
    :if ([:typeof $wgrIP] != "ip") do={
        :onerror wgrDNSError in={
            :set wgrIP [:resolve domain-name=$wgrServerName type=ipv4]
        } do={ :error ("Cannot resolve wgrServer to IPv4. Check /ip/dns and WAN access. " . $wgrDNSError) }
    }
    :if ([:typeof $wgrIP] != "ip") do={ :error "wgrServer requires an IPv4 address or a DNS name with an A record" }
    :if (($wgrIP in 192.0.2.0/24) || ($wgrIP in 198.51.100.0/24) || ($wgrIP in 203.0.113.0/24)) do={ :error "Replace the example wgrServer with your real server IP" }
    :if (($wgrIP in 0.0.0.0/8) || ($wgrIP in 127.0.0.0/8) || ($wgrIP in 169.254.0.0/16) || ($wgrIP in 172.31.254.0/30) || ($wgrIP in 224.0.0.0/3)) do={ :error "Invalid upstream wgrServer" }
    :if (([:typeof $wgrPort] != "num") || ($wgrPort < 1) || ($wgrPort > 65535)) do={ :error "Set wgrPort to the server UDP port, 1 to 65535" }
    :if (([:typeof $wgrClientPort] != "num") || ($wgrClientPort < 1) || ($wgrClientPort > 65535)) do={ :error "Set wgrClientPort to your WireGuard interface listen port" }
    :if ([:len [/interface/wireguard/find where listen-port=$wgrClientPort]] = 0) do={ :error "No WireGuard interface has this listen port" }
    :if (($wgrProfile != "quic") && ($wgrProfile != "dns") && ($wgrProfile != "stun") && ($wgrProfile != "sip") && ($wgrProfile != "none")) do={ :error "Set wgrProfile to quic, dns, stun, sip or none" }
    :if ([:len [:tostr $wgrJc]] = 0) do={ :set wgrJc 3 }
    :if (([:typeof $wgrJc] != "num") || ($wgrJc < 0) || ($wgrJc > 32)) do={ :error "Set wgrJc to an integer from 0 to 32" }
    :local wgrLocalPort $wgrPort
    :if ($wgrLocalPort < 1024) do={ :set wgrLocalPort 51820 }

    :local wgrVersion [/system/resource/get version]
    :if (!($wgrVersion ~ "^7[.](2[5-9]|[3-9][0-9]|[0-9][0-9][0-9])")) do={ :error "This script targets RouterOS 7.25 or later in the 7.x series" }
    :if ([:len [/system/package/find where name="container" and disabled=no]] = 0) do={ :error "Install the matching RouterOS container package first" }
    :if ([/system/device-mode/get container] = false) do={ :error "Enable containers in device mode first. See RouterOS.md" }
    :if ([:len [/interface/list/find where name="WAN"]] = 0) do={ :error "A WAN interface list containing your internet uplink is required. See RouterOS.md for manual setup" }

    :local wgrPlatform [/system/resource/get architecture-name]
    :local wgrImage [:tostr $wgrArch]
    :if ([:len $wgrImage] = 0) do={ :set wgrImage "auto" }
    :if ($wgrImage = "auto") do={
        :if ($wgrPlatform = "arm64") do={ :set wgrImage "arm64" }
        :if ($wgrPlatform = "arm") do={
            :set wgrImage "armv7"
            :if (([/system/resource/get cpu] ~ "EN7562") || ([/system/resource/get board-name] ~ "hEX|E50UG|E60iUGS")) do={ :set wgrImage "armv5" }
        }
        :if (($wgrPlatform = "x86_64") || ($wgrPlatform = "x86-64") || ($wgrPlatform = "x86")) do={ :set wgrImage "amd64" }
    }
    :if (($wgrImage != "arm64") && ($wgrImage != "armv7") && ($wgrImage != "armv5") && ($wgrImage != "amd64")) do={ :error "Unsupported architecture. See RouterOS.md" }

    # Refuse to overwrite an existing installation, image or root directory.
    :if (([:len [:tostr $wgrStorage]] = 0) || ($wgrStorage ~ "^/|[.][.]|//|/\$")) do={ :error "Use a mounted path like usb1 without a leading or trailing slash" }
    :local wgrRoot ($wgrStorage . "/wgrelay")
    :local wgrFile ($wgrStorage . "/wgrelay-0.3.0-" . $wgrImage . ".tar")
    :if ([:len [/file/find where name=$wgrStorage]] = 0) do={ :error "Storage not found. Check /file/print and wgrStorage" }
    :if ([:len [/file/find where name=$wgrRoot or name=$wgrFile]] > 0) do={ :error "WGRelay storage paths already exist. Check Files" }
    :if ([:len [/container/find where name="wgrelay" or root-dir=$wgrRoot]] > 0) do={ :error "Container name or root directory in use" }
    :if ([:len [/container/envs/find where list="wgrelay"]] > 0) do={ :error "Environment list wgrelay already exists" }
    :if ([:len [/interface/find where name="veth-wgrelay"]] > 0) do={ :error "veth-wgrelay already exists" }
    :if ([:len [/ip/firewall/nat/find where comment="wgrelay"]] > 0) do={ :error "WGRelay NAT rule already exists" }
    :if ([:len [/ip/firewall/filter/find where comment="wgrelay"]] > 0) do={ :error "WGRelay filter already exists" }
    :foreach wgrID in=[/ip/address/find] do={
        # /ip/address can return address as text. Convert before subnet checks.
        :local wgrText [:tostr [/ip/address/get $wgrID address]]
        :if (!($wgrText ~ "/")) do={ :set wgrText ($wgrText . "/32") }
        :local wgrSlash [:find $wgrText "/"]
        :local wgrHost [:toip [:pick $wgrText 0 $wgrSlash]]
        :local wgrBits [:tonum [:pick $wgrText ($wgrSlash + 1) [:len $wgrText]]]
        :if ($wgrBits = 0) do={ :error "An existing interface uses /0" }
        :local wgrMask (255.255.255.255 << (32 - $wgrBits))
        :if ($wgrHost = $wgrIP) do={ :error "The upstream address belongs to this router" }
        :if (($wgrHost in 172.31.254.0/30) || (($wgrHost & $wgrMask) = (172.31.254.1 & $wgrMask))) do={ :error "Address overlap with 172.31.254.0/30. See RouterOS.md" }
    }
    :if ([:len [/ip/route/find where dst-address in 172.31.254.0/30]] > 0) do={ :error "An existing route uses 172.31.254.0/30 or a subnet" }
    :put ("Upstream " . $wgrServerName . " -> " . [:tostr $wgrIP] . ":" . $wgrPort . " (pinned at installation). Use this IP for WAN route exceptions.")

    # Use the immutable images-v0.3.0 commit. GitHub release redirects can exceed RouterOS HTTP header limits.
    :local wgrURL ("https://raw.githubusercontent.com/lowercase78/wgrelay/2328332cfcc1157f0260204cd2c052706762a179/wgrelay-" . $wgrImage . ".tar")
    :local wgrBytes 0
    :if ($wgrImage = "amd64") do={ :set wgrBytes 512000 }
    :if ($wgrImage = "arm64") do={ :set wgrBytes 440320 }
    :if ($wgrImage = "armv7") do={ :set wgrBytes 471040 }
    :if ($wgrImage = "armv5") do={ :set wgrBytes 450560 }
    :put ("Downloading " . $wgrURL)
    /tool/fetch url=$wgrURL dst-path=$wgrFile check-certificate=yes http-max-redirect-count=0 output=file
    :if ([:len [/file/find where name=$wgrFile]] != 1) do={ :error "Image download failed" }
    :if ([/file/get [find where name=$wgrFile] size] != $wgrBytes) do={ :error "Unexpected archive size. Check the downloaded file before retrying" }

    /interface/veth/add name=veth-wgrelay address=172.31.254.2/30 gateway=172.31.254.1
    /ip/address/add address=172.31.254.1/30 interface=veth-wgrelay comment="wgrelay"
    # Block outbound loops before static forward rules. Do not add any allow rules.
    :local wgrRules [/ip/firewall/filter/find where chain="forward" and dynamic=no]
    :if ([:len $wgrRules] > 0) do={
        /ip/firewall/filter/add chain=forward in-interface=veth-wgrelay out-interface-list=!WAN action=drop comment="wgrelay" place-before=[:pick $wgrRules 0]
    } else={
        /ip/firewall/filter/add chain=forward in-interface=veth-wgrelay out-interface-list=!WAN action=drop comment="wgrelay"
    }
    /ip/firewall/nat/add chain=srcnat src-address=172.31.254.2 dst-address=$wgrIP protocol=udp dst-port=$wgrPort out-interface-list=WAN action=masquerade comment="wgrelay"

    /container/envs/add list=wgrelay key=LISTEN value=("172.31.254.2:" . $wgrLocalPort)
    /container/envs/add list=wgrelay key=CLIENT value=("172.31.254.1:" . $wgrClientPort)
    /container/envs/add list=wgrelay key=SERVER value=([:tostr $wgrIP] . ":" . $wgrPort)
    /container/envs/add list=wgrelay key=MODE value="wg"
    /container/envs/add list=wgrelay key=PROFILE value=$wgrProfile
    /container/envs/add list=wgrelay key=JC value=[:tostr $wgrJc]
    /container/envs/add list=wgrelay key=JMIN value="50"
    /container/envs/add list=wgrelay key=JMAX value="400"
    /container/add name=wgrelay file=$wgrFile interface=veth-wgrelay envlists=wgrelay root-dir=$wgrRoot logging=yes start-on-boot=no

    :put "Waiting for the image to extract and start..."
    :onerror wgrErr in={
        :retry command={ /container/start [find where name="wgrelay"] } delay=1 max=60
    } do={ :error ("Start failed. Check /container/print detail and logs before retrying. " . $wgrErr) }
    :delay 3s
    :if ([/interface/veth/get [find where name="veth-wgrelay"] running] = false) do={ :error "Container interface inactive. Check /container/print detail and logs before changing your peer" }
    :put ("Check /log/print where topics~\"container\" for wgrelay ready. Relay endpoint 172.31.254.2:" . $wgrLocalPort)
    :put "Your peer is unchanged. Save its original endpoint and check routing and firewall rules before switching. Enable start-on-boot after testing."
}
