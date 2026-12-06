# Staydex distribution

Staydex has a local host for the restaurant and hotel applications. Staff and guest phones connect to that host. The Internet can be disconnected during local operations as long as the host computer and local Wi-Fi are reachable.

| Platform | Distribution | Verification |
| --- | --- | --- |
| Linux x64 | `Staydex-Setup-linux-amd64.sh` and the mobile launcher update below. Docker Engine and Compose are required. | The installer archive was verified and its POS started from the extracted runtime on an isolated Docker network. |
| Windows x64 | Native Inno Setup build kit. The intended Windows EXE includes its own runtime and local databases. | Source and first-install smoke test are included. A Windows build, real install and publisher signing are still required. |
| Android and iPhone | Staydex launcher opens in the browser and can be added to the home screen. A trusted HTTPS origin supports the installable web app. | Mobile Chromium verified the manifest, icons, module links, and offline launcher. Physical Android and iPhone checks are still required. |

## Add phones to an existing Linux installation

Run the mobile update on the Staydex computer. Replace the example IP with that computer's stable address on the restaurant's Wi-Fi.

```sh
bash Staydex-Mobile-Update.sh --lan 192.168.10.25
```

On the phone, connect to the same local network and open `http://192.168.10.25:17951/start`. **Open POS** and **Open Hotel** connect to the local host and require the respective staff account. In Safari use **Share → Add to Home Screen**. In Chrome use **Install Staydex** when offered, or **Add to Home screen**. On a plain HTTP LAN, use the browser link or a shortcut where supported. Use trusted HTTPS for full PWA installation and service worker support.

Create guest table labels from the stable POS address. Guests scan their table card and enter the staff-issued visit code. Staff and guest links still depend on the counter's host being reachable. The PWA caches its launcher only, so it never queues payments or shows cached guest bills when the server is down.

## Windows release kit

The bundle includes an upstream revision, the Staydex restaurant patch, Hotel Front Desk source, Windows builder and clean-install smoke test. Build it on Windows x64, sign with the publisher certificate and verify in a Windows VM with Internet disconnected before distributing the installer to customers. See the kit's Windows README.

## Commercial distribution

Staydex POS incorporates AGPL-licensed OrderRestro. The installer builds include the exact corresponding source and original license. Provide the corresponding source to recipients, including users who access a modified deployment over a network where the AGPL requires it. For proprietary licensing, obtain terms from the original rights holder. Staydex uses its own brand marks.

The mobile launcher is a web app. Native Play Store and App Store releases require their own packaging, signing and store review.
