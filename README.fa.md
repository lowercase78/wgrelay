<div dir="rtl">

# راهنمای فارسی WGRelay نسخهٔ ۰٫۴٫۰

[English](README.md) · [دانلود بستهٔ کامل](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-0.4.0.zip) · [دانلود فایل‌ها](https://github.com/lowercase78/wgrelay/releases/tag/v0.4.0) · [راهنمای کامل میکروتیک](RouterOS.md)

با WGRelay می‌توانید تونل WireGuard را روی میکروتیک نگه دارید و آدرس واقعی سرور و تنظیمات بسته‌ها را روی دستگاه دیگری وارد کنید. برای هر Peer یک نمونه از برنامه با پورت محلی جداگانه اجرا کنید. **کلید خصوصی و کلید مشترک (PSK) را در WGRelay وارد نکنید.**

یکی از سه روش زیر را انتخاب کنید. برای اجرای داکر یا فایل اجرایی روی یک دستگاه جداگانه، به قابلیت کانتینر روی میکروتیک نیازی ندارید.

## پیش از شروع

از شبکهٔ محلی به روتر وصل شوید. نام Peer، آدرس و پورت فعلی سرور را برای بازگشت به تنظیمات قبلی یادداشت کنید. پورت اینترفیس WireGuard را از ستون `listen-port` بخوانید.

<div dir="ltr">

~~~routeros
/interface/wireguard/print proplist=name,listen-port
/interface/wireguard/peers/print proplist=name,interface,endpoint-address,endpoint-port,responder
~~~

</div>

در دو روش اول فرض می‌کنیم روتر و دستگاه میزبان در یک شبکهٔ محلی هستند. **هر سه مقدار زیر را با مقادیر واقعی شبکهٔ خودتان جایگزین کنید.**

| متغیر | مقدار نمونه | کاربرد |
| --- | --- | --- |
| `LISTEN` | `192.168.88.10:51820` | آدرس ثابت دستگاهی که WGRelay روی آن اجرا می‌شود و یک پورت UDP آزاد روی آن |
| `CLIENT` | `192.168.88.1:13231` | آدرس مبدأ روتر در مسیر میزبان و پورت `listen-port` اینترفیس WireGuard |
| `SERVER` | `vpn.example.org:51820` | دامنه یا IP و پورت واقعی سرور VPN. دامنهٔ نمونه را با دامنهٔ سرور خودتان جایگزین کنید. |

بهتر است پورت `LISTEN` را با پورت سرور یکسان انتخاب کنید تا روی Peer فقط آدرس را تغییر دهید. اگر پورت سرور کمتر از ۱۰۲۴ است، می‌توانید برای `LISTEN` از پورت ۵۱۸۲۰ استفاده کنید.

**از ایجاد حلقهٔ مسیریابی جلوگیری کنید.** بسته‌های میزبان به آدرس واقعی سرور باید حتی پس از فعال شدن تونل از اینترنت مستقیم (WAN) خارج شوند. اگر مسیر پیش‌فرض روتر از تونل می‌گذرد، مسیر سرور و قوانین مسیریابی ترافیک عبوری از روتر را بررسی کنید. دسترسی به پورت محلی WGRelay را در فایروال میزبان به روتر محدود کنید. این پورت را روی اینترنت باز نکنید.

## روش اول – داکر روی یک دستگاه لینوکسی

دستور زیر را روی میزبان لینوکسی اجرا کنید. داکر به‌صورت خودکار ایمیج مناسب معماری دستگاه را دریافت می‌کند. برای مشاهدهٔ راهنما پیش از اجرا، از دستور `docker run --rm ghcr.io/lowercase78/wgrelay:0.4.0 --help` استفاده کنید. در حالت `--network host` کانتینر مستقیماً از آدرس شبکهٔ میزبان استفاده می‌کند و به `-p` نیازی ندارد.

<div dir="ltr">

~~~sh
docker run -d --name wgrelay --network host \
  --restart unless-stopped --cap-drop=ALL --read-only \
  --security-opt=no-new-privileges:true \
  -e LISTEN=192.168.88.10:51820 \
  -e CLIENT=192.168.88.1:13231 \
  -e SERVER=vpn.example.org:51820 \
  -e MODE=wg -e PROFILE=stun -e JC=3 \
  ghcr.io/lowercase78/wgrelay:0.4.0

docker logs --tail 20 wgrelay
~~~

</div>

برای نصب آفلاین، فایل `.tar` متناسب با پردازنده را از صفحهٔ دانلود بگیرید. برای نمونه روی پردازندهٔ x86-64 دستور `docker load -i wgrelay-amd64.tar` را اجرا کنید و در آخرین خط دستور `docker run`، نام ایمیج را به `wgrelay:amd64` تغییر دهید. برای معماری‌های دیگر از `arm64`، `armv7` یا `armv5` هم در نام فایل و هم در برچسب ایمیج استفاده کنید.

برای ساخت ایمیج از کد منبع، در پوشهٔ حاوی `Dockerfile` دستور `docker build -t wgrelay:local .` را اجرا کنید. در دستور بالا نیز نام ایمیج را به `wgrelay:local` تغییر دهید.

برای توقف و اجرای مجدد از `docker stop wgrelay` و `docker start wgrelay` استفاده کنید. اگر متغیرها را تغییر داده‌اید، پس از توقف با `docker rm wgrelay` کانتینر قبلی را حذف و دستور `docker run` را با مقادیر جدید اجرا کنید. در این فاصله ارتباط تونل قطع می‌شود.

در داکر و فایل اجرایی، `SERVER` دامنه همراه پورت را می‌پذیرد، مانند `vpn.example.org:51820`. برنامه در هر بار شروع فقط یک‌بار DNS را بررسی و اولین آدرس قابل‌استفاده را انتخاب می‌کند. IP انتخاب‌شده در پیام `ready` دیده می‌شود. اگر IP دامنه تغییر کرد، مسیر WAN و قوانین فایروال مربوط به IP جدید را اصلاح و برنامه یا کانتینر را دوباره راه‌اندازی کنید. دسترسی به DNS و سرور VPN باید از WAN برقرار بماند.

## روش دوم – فایل اجرایی بدون داکر

فایل مناسب را از جدول بگیرید. پیش از اجرا، مقدار SHA-256 فایل را با [فهرست منتشرشده](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/SHA256SUMS.txt) مقایسه کنید. در لینوکس از `sha256sum`، در مک از `shasum -a 256` و در پاورشل از `Get-FileHash` به همراه نام فایل استفاده کنید.

| سیستم‌عامل | فایل اجرایی |
| --- | --- |
| لینوکس | [AMD64](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-linux-amd64) · [ARM64](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-linux-arm64) · [ARMv7](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-linux-armv7) · [ARMv5](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-linux-armv5) |
| مک | [Apple Silicon](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-macos-arm64) · [Intel](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-macos-amd64) |
| ویندوز | [x64](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-windows-amd64.exe) · [ARM64](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-windows-arm64.exe) |

نسخه‌های ویندوز و مک امضای ناشر ندارند و نسخهٔ مک تأیید رسمی اپل را دریافت نکرده است. سیاست‌های امنیتی دستگاهتان را رعایت کنید.

### لینوکس و مک

ترمینال را در پوشهٔ دانلود باز کنید. در خط اول نام فایل خود را وارد کنید. برای مثال در مک با پردازندهٔ Apple Silicon مقدار `bin` برابر `./wgrelay-macos-arm64` است.

<div dir="ltr">

~~~sh
bin=./wgrelay-linux-amd64
chmod +x "$bin"
"$bin" --version
"$bin" --help
LISTEN=192.168.88.10:51820 CLIENT=192.168.88.1:13231 \
SERVER=vpn.example.org:51820 MODE=wg PROFILE=stun JC=3 "$bin"
~~~

</div>

### ویندوز با PowerShell

پاورشل را در پوشهٔ فایل اجرایی باز کنید. در ویندوز ARM64 نام فایل را در خط اول تغییر دهید.

<div dir="ltr">

~~~powershell
$bin = '.\wgrelay-windows-amd64.exe'
& $bin --version
& $bin --help
$env:LISTEN = '192.168.88.10:51820'
$env:CLIENT = '192.168.88.1:13231'
$env:SERVER = 'vpn.example.org:51820'
$env:MODE = 'wg'
$env:PROFILE = 'stun'
$env:JC = '3'
& $bin
~~~

</div>

برنامه را تا زمانی که به تونل نیاز دارید باز نگه دارید. با `Ctrl+C` متوقف می‌شود. برای تغییر تنظیمات، برنامه را با متغیرهای جدید دوباره اجرا کنید.

## روش سوم – نصب مستقیم روی میکروتیک

این روش برای RouterOS از نسخهٔ ۷٫۲۵ به بعد در شاخهٔ ۷ است. بستهٔ `container` باید نصب و در `device-mode` فعال باشد. به فضای ذخیره‌سازی قابل‌نوشتن، DNS و HTTPS، فهرست `WAN` شامل رابط اینترنت و زیرشبکهٔ آزاد `172.31.254.0/30` نیاز دارید. مسیر دیسک را با `/file/print` بررسی کنید.

پس از بررسی [اسکریپت نصب](install.rsc)، دامنه یا IPv4 سرور، پورت سرور، پورت اینترفیس و نام دیسک را اصلاح و کل بلوک را در ترمینال میکروتیک وارد کنید. در `wgrServer` فقط نام دامنه یا IP بنویسید، بدون `https://` و بدون پورت. پورت را جداگانه در `wgrPort` وارد کنید. نصب‌کننده معماری را تشخیص می‌دهد و تنظیمات Peer را دست‌نخورده می‌گذارد.

<div dir="ltr">

~~~routeros
{
    :global wgrServer "vpn.example.org"
    :global wgrPort 51820
    :global wgrClientPort 13231
    :global wgrStorage "usb1"
    :global wgrProfile "stun"
    :global wgrArch "auto"
    :global wgrJc 3
    /tool/fetch url="https://raw.githubusercontent.com/lowercase78/wgrelay/01f001d8a7183388c53a22d7db8f9cb96a056bb5/install.rsc" check-certificate=yes http-max-redirect-count=0 dst-path="wgrelay-install.rsc" output=file
    /import file-name="wgrelay-install.rsc"
}
~~~

</div>

وضعیت را با `/container/print detail` و `/log/print where topics~"container"` بررسی کنید. در این روش آدرس رله `172.31.254.2` است. پورت محلی همان پورت سرور است، مگر اینکه پورت سرور کمتر از ۱۰۲۴ باشد که در این صورت پورت محلی ۵۱۸۲۰ خواهد بود.

برای دامنه، نصب‌کننده پیش از هر تغییری از DNS روتر یک پاسخ IPv4 می‌گیرد. اگر DNS خطا بدهد یا آدرس معتبر نباشد، نصب متوقف می‌شود. همان IP عددی در `SERVER` و قانون NAT ذخیره می‌شود تا مقصد هر دو یکسان بماند. اگر دامنه چند پاسخ داشته باشد، یک IP انتخاب می‌شود. تغییر IP دامنه به‌صورت خودکار دنبال نمی‌شود و راه‌اندازی دوبارهٔ این کانتینر هم IP ذخیره‌شده را عوض نمی‌کند. برای تغییر آن، [IP سرور، NAT و مسیرهای WAN را با هم به‌روز کنید](RouterOS.md#server-domains-and-address-changes).

## انتخاب پروفایل و حالت سرور

- برای WireGuard معمولی از `MODE=wg` استفاده کنید. مقادیر `stun`، `sip`، `dns` و `quic` برای `PROFILE` به‌ترتیب یک درخواست STUN، یک پیام SIP OPTIONS، یک پرس‌وجوی DNS یا یک بسته شبیه QUIC پیش از شروع ارتباط به همان سرور می‌فرستند. ترافیک تونل در این پروتکل‌ها کپسوله نمی‌شود و ممکن است همچنان قابل تشخیص باشد.
- تعداد بسته‌های تصادفی را با `JC` بین ۰ تا ۳۲ تعیین کنید. اندازهٔ پیش‌فرض آن‌ها بین ۵۰ تا ۴۰۰ بایت است. برای آزمایش بدون هیچ بستهٔ اضافه، هر دو مقدار `PROFILE=none` و `JC=0` را تنظیم کنید. برای الگوی سفارشی از `PROFILE=custom` و حداقل یکی از متغیرهای `I1` تا `I5` استفاده کنید.
- برای سرور سازگار با AmneziaWG، پیش از تغییر Peer مقدار `MODE=awg`، کلید عمومی اینترفیس روتر در `CLIENT_PUBLIC_KEY`، کلید عمومی سرور در `SERVER_PUBLIC_KEY` و مقادیر `H1` تا `H4` و `S1` تا `S4` را مطابق تنظیمات سرور وارد کنید. در داکر هر متغیر را با `-e` پیش از نام ایمیج قرار دهید. [دستورهای میکروتیک برای AmneziaWG](RouterOS.md#amneziawg) را جداگانه ببینید. اگر `S4` بزرگ‌تر از صفر است، فضای لازم را در MTU در نظر بگیرید.

## تنظیم AmneziaWG 3

برای فعال‌سازی محافظت سرآیند در AWG 3، مقدار مشترک `HeaderProtectionKey` سرور را در `HEADER_PROTECTION_KEY` وارد کنید. این مقدار باید کلید ۳۲ بایتی با قالب ۶۴ رقم هگزادسیمال یا base64 استاندارد باشد. حالت باید `MODE=awg` باشد و همهٔ مقادیر `S1` تا `S4` باید حداقل ۱۲ و مطابق سرور باشند. کلید خصوصی WireGuard و PSK همچنان روی روتر می‌مانند.

در نمونهٔ داکر زیر، آدرس‌ها، کلیدهای عمومی، کلید محافظت سرآیند و مقادیر S/H را از تنظیمات خودتان جایگزین کنید. اگر `RandomTrailers` روی سرور فعال است، `RANDOM_TRAILERS=true` را قرار دهید.

<div dir="ltr">

~~~sh
docker run -d --name wgrelay --network host \
  --restart unless-stopped --cap-drop=ALL --read-only \
  --security-opt=no-new-privileges:true \
  -e LISTEN=192.168.88.10:51820 -e CLIENT=192.168.88.1:13231 \
  -e SERVER=vpn.example.org:51820 -e MODE=awg -e PROFILE=stun -e JC=3 \
  -e CLIENT_PUBLIC_KEY=ROUTER_PUBLIC_KEY -e SERVER_PUBLIC_KEY=SERVER_PUBLIC_KEY \
  -e S1=15 -e S2=18 -e S3=20 -e S4=25 \
  -e H1=123456-123500 -e H2=67543 -e H3=123123 -e H4=32345-32350 \
  -e HEADER_PROTECTION_KEY=SERVER_HEADER_PROTECTION_KEY \
  -e RANDOM_TRAILERS=true \
  ghcr.io/lowercase78/wgrelay:0.4.0
~~~

</div>

برای کانتینر نصب‌شده روی خود میکروتیک، ابتدا آن را متوقف کنید و صبر کنید تا وضعیت آن `stopped` شود. پس از تنظیم `MODE=awg` و کلیدهای عمومی و S/H طبق [راهنمای میکروتیک](RouterOS.md#amneziawg)، متغیرهای زیر را یک‌بار اضافه کنید. به‌جای مقدار نمونه، کلید واقعی سرور را وارد کنید. برای ویرایش متغیر موجود از `set` استفاده کنید. سپس کانتینر را راه‌اندازی و اتصال را بررسی کنید.

<div dir="ltr">

~~~routeros
/container/envs/add list=wgrelay key=HEADER_PROTECTION_KEY value="SERVER_HEADER_PROTECTION_KEY"
/container/envs/add list=wgrelay key=RANDOM_TRAILERS value="true"
~~~

</div>

گزینهٔ `RANDOM_TRAILERS` دنباله‌های ورودی پیام‌های Handshake و Cookie را می‌پذیرد و پیش از ارسال به روتر حذف می‌کند. طول دنبالهٔ همین پیام‌ها در جهت خروجی صفر است و نسخهٔ بالادستی آزمایش‌شده آن را می‌پذیرد. فضای اضافه‌ای که سرور داخل محتوای رمز‌شدهٔ بسته‌های داده قرار دهد، بدون تغییر عبور می‌کند. WGRelay درون این محتوا فضای اضافه تولید نمی‌کند. متادیتای اختیاری `RelayPath` و تنظیم سفارشی زمان‌سنج هر Peer در تنظیمات پشتیبانی‌شده قرار ندارند.

آزمون سازگاری با نسخهٔ رسمی `amneziawg-go/v3` برابر `v3.1.20261221` در ۱۲ ترکیب حالت و پروفایل موفق بوده است. این آزمون‌ها محافظت سرآیند، دنبالهٔ ورودی Handshake، چالش Cookie محافظت‌شده و پذیرش تلاش مجدد MAC2، محتوای رمز‌شده با فضای اضافه از سرور و تعویض کلید با آغاز از سمت سرور را پوشش می‌دهند. نتیجه به تنظیمات آزمایش‌شده مربوط است.

در [نتایج ماشین مجازی آنلاین](docs/performance-results.md)، مصرف CPU برای تنظیمات AWG آزمایش‌شده در نرخ ۲۵٬۰۰۰ بسته در ثانیه حدود ۱۱ تا ۱۲ درصد کاهش یافت و در این نرخ هیچ اتلاف بسته‌ای ثبت نشد. در نرخ ۱۰۰٬۰۰۰ بسته در ثانیه، یک هستهٔ CPU اشباع شد و اتلاف بسته رخ داد. گزارش شامل داده‌های خام، حافظه، تأخیر و [روش آزمون](docs/performance-method.md) است. ترافیک این آزمون مصنوعی و روی loopback است. تعیین کارایی واقعی میکروتیک به اندازه‌گیری روی همان دستگاه و شبکه نیاز دارد.

نصب‌کنندهٔ نهایی نسخهٔ ۰٫۴٫۰ روی RouterOS CHR 7.25.3 در QEMU بدون تغییر اجرا شد. ایمیج نهایی از HTTPS عمومی با بررسی گواهی دریافت شد و اتصال WireGuard روتر از طریق رله به سرور رسمی AWG 3 با محافظت هدر، تریلر تصادفی و padding محتوای رمز‌شده برقرار شد. هر دو مجموعهٔ پنج‌تایی ping با اندازه‌های ۵۶ و ۱۴۰۰ بایت بدون اتلاف موفق بودند. [گزارش اعتبارسنجی](docs/validation-v0.4.0.md) جزئیات و محدودیت‌ها را ثبت می‌کند. برای MTU، فضای `S4` و حداکثر padding محتوای سرور را در نظر بگیرید.

## اتصال روتر، آزمایش و بازگشت

پس از مشاهدهٔ پیام `wgrelay 0.4.0 ready` در خروجی یا گزارش برنامه، به ترمینال روتر برگردید. به‌جای `vpn-peer` نام Peer خود را بنویسید. دستور زیر باید دقیقاً یک نتیجه برگرداند.

<div dir="ltr">

~~~routeros
/interface/wireguard/peers/print count-only where name="vpn-peer"
~~~

</div>

با `Ctrl+X` حالت امن (Safe Mode) را فعال کنید. دستور زیر برای **دستگاه جداگانه** است. برای **کانتینر روی خود روتر** آدرس را به `172.31.254.2` تغییر دهید. اگر پورت محلی رله با پورت قبلی Peer فرق دارد، `endpoint-port=51820` را با پورت محلی درست به انتهای دستور اضافه کنید.

<div dir="ltr">

~~~routeros
/interface/wireguard/peers/set [find where name="vpn-peer"] endpoint-address=192.168.88.10
~~~

</div>

به یک مقصد در دسترس **داخل تونل** پینگ بفرستید. زمان آخرین اتصال باید تازه شود و هر دو شمارندهٔ `rx` و `tx` افزایش یابند.

<div dir="ltr">

~~~routeros
/interface/wireguard/peers/print proplist=name,current-endpoint-address,current-endpoint-port,last-handshake,rx,tx where name="vpn-peer"
~~~

</div>

اگر آزمایش موفق بود، با `Ctrl+X` تغییرات را ثبت کنید. فقط برای نصب روی خود روتر، راه‌اندازی خودکار را با `/container/set [find where name="wgrelay"] start-on-boot=yes` فعال کنید.

اگر ارتباط برقرار نشد، ابتدا آدرس و پورت قبلی Peer را برگردانید. در دستور زیر حتماً از آدرس و پورت ذخیره‌شدهٔ خودتان استفاده کنید. سپس `CLIENT`، قوانین فایروال و مسیر WAN تا سرور را بررسی کنید. [مراحل حذف کامل کانتینر از روتر](RouterOS.md#rollback-and-removal) در راهنمای میکروتیک آمده است.

<div dir="ltr">

~~~routeros
/interface/wireguard/peers/set [find where name="vpn-peer"] endpoint-address=203.0.113.10 endpoint-port=51820
~~~

</div>

</div>
