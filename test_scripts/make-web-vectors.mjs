// Writes crates/worktrail-core/tests/vectors/web.json: what upstream's built code (dist/src/web.js) and the
// JavaScript it stands on (`new URL`, `TextDecoder`) make of a set of inputs. The Rust test tests/web_vectors.rs
// makes the same from the same inputs and compares. It holds, among the rest, the inputs of upstream's test
// "the web: which addresses are public, and the text of a page", which test_scripts/upstream-tests.mjs leaves out
// (it calls upstream's functions, not the program). Run again when upstream's src/web.ts changes:
//   node test_scripts/make-web-vectors.mjs [path to upstream's dist]
// Nothing of upstream is changed and nothing is asked of the network.
import { writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const dist = resolve(process.argv[2] ?? join(here, "..", "..", "worktree", "dist"));
const { publicAddress, htmlText } = await import(pathToFileURL(join(dist, "src", "web.js")).href);

const ADDRESSES = [
  // Upstream's own test.
  "8.8.8.8", "93.184.216.34", "2606:4700:4700::1111", "::ffff:8.8.8.8",
  "127.0.0.1", "10.1.2.3", "172.16.0.1", "172.31.255.255", "192.168.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "224.0.0.1", "255.255.255.255", "::1", "::", "fe80::1", "fc00::1", "fd12:3456::1", "ff02::1",
  "::ffff:10.0.0.1", "::ffff:127.0.0.1", "not an address", "",
  // The edges of every range.
  "0.255.255.255", "1.0.0.0", "9.255.255.255", "11.0.0.0", "100.63.255.255", "100.127.255.255", "100.128.0.0", "126.255.255.255", "128.0.0.0", "169.253.255.255", "169.255.0.0", "172.15.255.255", "172.32.0.0",
  "191.255.255.255", "192.0.0.1", "192.0.1.0", "192.0.2.5", "192.0.3.0", "192.167.255.255", "192.169.0.0", "198.17.255.255", "198.18.0.1", "198.19.255.255", "198.20.0.0", "198.51.100.7", "198.51.101.0", "203.0.113.9", "203.0.114.0",
  "223.255.255.255", "239.255.255.255", "240.0.0.0",
  "::2", "64:ff9b::808:808", "64:ff9b:1::1", "64:ff9b:2::1", "100::1", "100:0:0:1::1", "2001:db8::1", "2001:db9::1", "2002::1", "2002:808:808::1", "2003::1", "fbff::1", "fdff::1", "fe00::1", "fe7f::1", "febf::1", "fec0::1", "feff::1", "ff00::1",
  "2001:4860:4860::8888", "2a00:1450:4001::1", "::ffff:7f00:1", "::ffff:808:808", "::ffff:a00:1", "::FFFF:127.0.0.1", "::ffff:1.2.3", "0:0:0:0:0:ffff:127.0.0.1", "0:0:0:0:0:ffff:8.8.8.8", "::127.0.0.1", "::8.8.8.8",
  // What is not an address at all.
  "1.2.3", "1.2.3.4.5", "01.2.3.4", "1.2.3.04", "256.1.1.1", "1.2.3.4 ", " 1.2.3.4", "0x7f.0.0.1", "2130706433", "localhost", "example.com", "[::1]", "::1%lo0", "fe80::1%en0", "1::2::3", ":::", "12345::1", "g::1", "1:2:3:4:5:6:7:8", "1:2:3:4:5:6:7:8:9", "1:2:3:4:5:6:7",
];

const BASE = "https://site.example/dir/page?q=1#part";
const PAGES = [
  // Upstream's own test.
  '<title> A &lt;b&gt; </title><body><h2>One</h2><table><tr><td>a</td><td>b</td></tr></table><a href="//other.example/x">go</a> <a href="#top">top</a> <a href="mailto:a@b.c">mail</a><noscript>no</noscript>&#x391;&#946;&unknown;</body>',
  "", "plain text, no tags", "<p>one</p><p>two</p>", "<TITLE\nclass=x>Up\n per  case</TITLE><H1 id=a>Head</H1><P>text</P>",
  "<title>first</title><title>second</title>x", "<title>" + "long ".repeat(100) + "</title>", "<title>never closed <p>a</p>", "<titles>no</titles><title>yes</title>",
  "<!-- a <b>comment</b> --><p>shown</p><!-- unclosed <p>lost</p>", "<script>var a = '<p>no</p>';</script><p>yes</p><SCRIPT type=x>no</Script >after",
  "<style>p{}</style><svg><text>no</text></svg><template>no</template><iframe src=x>no</iframe><object>no</object><select><option>no</option></select><canvas>no</canvas>yes",
  "<script>never closed <p>still here</p>", "<scripts>kept</scripts> <header>kept too</header> <heading>and this</heading>", "<head><title>T</title><meta charset=utf-8></head><body>B</body>",
  "<script>a</script >b<script>c</style>d</script>e", "<style>a</STYLE\n>b", "<noscript>a<noscript>b</noscript>c</noscript>d", "<svg>a</svg\t\n>b<svg>c</svgx>d</svg>e",
  '<a href="/abs">abs</a> <a href="rel">rel</a> <a href="../up">up</a> <a href="?x=2">query</a> <a href="https://other.example/a b">space</a>',
  "<a href='single'>s</a> <a href=bare>b</a> <a href = \"spaced\" class=x>sp</a> <a class=x href=\"later\">l</a> <a data-href=\"no\">data</a> <a nohref>none</a>",
  '<a href="javascript:alert(1)">js</a> <a href="JAVASCRIPT:x">JS</a> <a href="tel:123">tel</a> <a href="data:text/plain,x">data</a> <a href="ftp://files.example/x">ftp</a> <a href="">empty</a> <a href="  /trim  ">trim</a>',
  '<a href="/a"></a><a href="/b"> </a><a href="/c"><img src=x></a><a href="/d"><b>bold</b> text</a>', '<a href="/x?a=1&amp;b=2">amp</a> <a href="/y?a=1&b=2">raw</a> <a href="http://[bad">bad</a> <a href="//">no host</a> <a href="https://">none</a>',
  '<a href="/one">one <a href="/two">two</a> three</a>', '<A HREF="/UP">UP</A> <a href="/open">never closed', '<a href="/Αθήνα?q=ελληνικά">Αθήνα</a> <a href="/a%20b">pct</a> <a href="/a/./b/../c">dots</a>',
  "<a\nhref=\"/nl\"\n>new\nline</a> <ahref=\"/no\">no</a> <abbr href=\"/no\">abbr</abbr> <a xhref=\"/no\">x</a> <a x-href=\"/hy\">hy</a>",
  "a<br>b<br/>c<BR clear=all>d<brx>e", "<h1>1</h1><h2>2</h2><h3>3</h3><h4>4</h4><h5>5</h5><h6>6</h6><h7>7</h7><hr><hgroup>g</hgroup>",
  "<ul><li>a</li><li class=x>b<ul><li>c</li></ul></li></ul><ol><li>d</ol><link rel=x><listing>l</listing>", "<table><tr><th>h1</th><th>h2</th></tr><tr><td>a</td><td>b</td></tr></table><tdx>x</tdx></td >y</TH>z",
  "<div>a</div><section>b</section><article>c</article><header>d</header><footer>e</footer><main>f</main><aside>g</aside><nav>h</nav><blockquote>i</blockquote><pre>j\n  k</pre><figure>l<figcaption>m</figcaption></figure><form>n</form><dl><dt>o</dt><dd>p</dd></dl>",
  "<span>a</span><b>b</b><i>c</i><em>d</em>e<p>f<span>g</span>h</p>", "a\n\n\n\n\nb\n \n \nc\t\td   e\r\nf\x0cg\x0bh", " \n lead and trail \n ", "a b c　d﻿e",
  "&amp;&lt;&gt;&quot;&apos;&nbsp;|&ndash;&mdash;&hellip;&laquo;&raquo;&lsquo;&rsquo;&ldquo;&rdquo;&copy;&reg;&trade;&euro;&pound;&deg;&middot;&bull;&times;&rarr;&larr;",
  "&AMP; &Lt; &NBSP;x &Eacute; &eacute; &alpha; &amp &amp;amp; &#38;lt; &; &#; &#x; &a1; &1a;", "&#65;&#x41;&#X41;&#0;&#x0;&#1114111;&#1114112;&#x10FFFF;&#x110000;&#99999999999999999999;&#xFFFFFFFFFFFFFFFFFFFF;&#128512;&#x1F600;&#12a;&#x1g;",
  "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>", "<p title=\"a > b\">attr</p>", "a < b and c > d", "<<p>>x<</p>>", "<p>unclosed tag <b", "x<>y< >z",
  "<p>Ελληνικά <b>έντονα</b></p><h2>Τίτλος</h2><li>στοιχείο</li>", "<p>😀 emoji &#128512;</p>", "ſcript <ſcript>long s</ſcript> K <a href=\"/k\">K</a>",
  "<title>a<b>b</b>c &amp; d</title>", "<title></title>t", "<body><title>in body</title>after</body>", "<svg><title>svg title</title></svg><title>real</title>",
  "<td>a</td><td>b</td>\n<td>c</td>", "<p>a</p>\n\n<p>b</p>\n\n\n<p>c</p>", "<li>a\n<li>b\n<li>c", "<h1>\n  Spread\n  out\n</h1>", "<h2></h2><h3> </h3>x", "<pre>  keep?\n    indent</pre>",
  "<a href='/q\"uote'>q</a> <a href=\"/a'p\">p</a> <a href=/bare>more</a>text</a>", "<a href=\"/x\">a</a\n> <a href=\"/y\">b</a >", "<a href=\"//other.example\">o</a> <a href=\"http:/one\">one</a> <a href=\"HTTPS://UP.example/A\">up</a> <a href=\"http://user:pw@h.example/\">cred</a>",
  "<a href=\"/x\">[brackets]</a> <a href=\"/y)\">paren</a>", "<p>one<br>two</p><p>three</p>", "<dl><dt>t</dt><dd>d</dd></dl><hr/><h1>H</h1>",
  "text <a href=\"http://xn--mxahbxey0c.example/\">puny</a> <a href=\"http://παράδειγμα.example/δ\">idn</a> <a href=\"http://EXAMPLE.com:80/\">port</a> <a href=\"https://example.com:443/x\">tls</a> <a href=\"http://example.com:8080\">p</a>",
  "<a href=\"http://0x7f.1/\">hex</a> <a href=\"http://2130706433/\">int</a> <a href=\"http://[::1]:8080/x\">v6</a> <a href=\"http://1.2.3.4.5/\">five</a> <a href=\"http://a..b/\">dots</a> <a href=\"http://exa mple.com/\">sp</a>",
  "<a href=\"\\\\back\\slash\">bs</a> <a href=\"/a\tb\nc\">ws</a> <a href=\"/h#frag\">frag</a> <a href=\"/p?q=a b#f g\">q</a> <a href=\"/%zz%41\">pct</a> <a href=\"/a|b{c}^`\">odd</a> <a href=\"/a\"b\">q</a>",
];
const BASES = ["https://site.example/dir/page", "http://site.example", "https://site.example/a/b/?x#y", "http://127.0.0.1:8080/x/y.html", "not a base"];

const URLS = [
  ["https://example.com", null], ["HTTP://EXAMPLE.COM:80/A?b#c", null], ["https://example.com:443/", null], ["http://example.com:8080/a/../b/./c", null], ["example.com", null], ["//example.com/x", null], ["/path", null], ["", null],
  ["http://user:pw@example.com/", null], ["http://user@example.com/", null], ["http://:pw@example.com/", null], ["http://@example.com/", null], ["file:///etc/passwd", null], ["ftp://example.com/x", null], ["javascript:alert(1)", null], ["mailto:a@b.c", null], ["data:text/plain,x", null],
  ["http://", null], ["http:///x", null], ["http:example.com", null], ["http:/example.com", null], ["http:\\\\example.com\\a", null], ["https://exa mple.com/", null], ["http://[::1]/", null], ["http://[::ffff:127.0.0.1]/", null], ["http://[::ffff:7f00:1]:81/x", null], ["http://[fe80::1%25en0]/", null],
  ["http://0x7f.1/", null], ["http://2130706433/", null], ["http://017700000001/", null], ["http://127.1/", null], ["http://0/", null], ["http://1.2.3.4.5/", null], ["http://256.1.1.1/", null], ["http://0.0.0.0/", null], ["http://127.0.0.1:1/x", null], ["http://localhost./", null], ["http://LOCALHOST/", null],
  ["http://παράδειγμα.example/δρόμος?ερώτηση=ναι#τμήμα", null], ["http://xn--mxahbxey0c.example/", null], ["http://example.com/a b?c d#e f", null], ["http://example.com/%41%zz?%41", null], ["http://example.com:99999/", null], ["http://example.com:/", null], ["http://example.com:0/", null],
  ["  http://example.com/trim  ", null], ["http://example.com/\ttab\nnl", null], ["http://example.com/#", null], ["http://example.com/?", null], ["http://example.com/a#b#c", null], ["http://a..b/", null], ["http://a_b.example/", null], ["http://-a.example/", null], ["http://example.com./x", null], ["http://1.2.3/", null],
  ["/next", "http://site.example/a/b"], ["next", "http://site.example/a/b"], ["../up", "http://site.example/a/b/c"], ["?q=2", "http://site.example/a/b?q=1#f"], ["#only", "http://site.example/a/b?q=1"], ["//other.example/x", "https://site.example/a"], ["https://other.example/", "http://site.example/a"],
  ["http://10.0.0.1/inside", "http://site.example/"], ["file:///etc/passwd", "http://site.example/"], ["", "http://site.example/a?b#c"], ["http:next", "http://site.example/a/b"], ["https:next", "http://site.example/a/b"], [" /sp ", "http://site.example/a"], ["\\\\evil.example/x", "http://site.example/a"],
];
const url = ([given, base]) => {
  try {
    const u = base === null ? new URL(given) : new URL(given, new URL(base));
    const out = { protocol: u.protocol, username: u.username, password: u.password, hostname: u.hostname, port: u.port, pathname: u.pathname };
    u.hash = "";
    return { ...out, href: u.href };
  } catch {
    return null;
  }
};

// Bytes as hex, a label as a header or a page would give it: the text, as `decoded` of upstream makes it.
const hex = (text, encoding) => Buffer.from(text, encoding).toString("hex");
const TEXTS = [
  [null, hex("plain Αβγ €", "utf8")], [null, "efbbbf" + hex("with a mark", "utf8")], [null, "ff41c3"], [null, "fffe4100"], ["utf-8", hex("Αβγ", "utf8")], ["UTF8", "efbbbf" + hex("Αβγ", "utf8")], ["utf-8", "c328a0a1e282"],
  ["windows-1253", "c1e2e3a4"], ["WINDOWS-1253", "c1e2e3"], ["iso-8859-7", "c1e2e3a4"], ["greek", "c1e2e3"], ["ISO_8859-7", "c1e2e3"], ["windows-1252", "e9809f"], ["iso-8859-1", "e9809f"], ["latin1", "e9809f"], ["ascii", "41e9"], ["us-ascii", "41e9"],
  ["utf-16le", "ff fe 91 03 b2 03".replaceAll(" ", "")], ["utf-16le", "9103b203"], ["utf-16", "9103b203"], ["utf-16be", "feff03910 3b2".replaceAll(" ", "")], ["utf-16be", "039103b2"], ["utf-16le", "efbbbf4100"], ["utf-8", "fffe4100"],
  ["shift_jis", "82a0"], ["euc-kr", "b0a1"], ["gbk", "c4e3"], ["big5", "a741"], ["koi8-r", "c1c2"], ["iso-8859-2", "b1"], ["windows-1251", "c0"], ["x-user-defined", "80ff"], ["replacement", "41"], ["iso-2022-kr", "41"],
  ["nonsense", hex("fallback Αβγ", "utf8")], ["utf-7", "2b414441"], ["", "41"], ["utf_8", "41"], ["unicode-1-1-utf-8", "ce91"], ["x-cp1253", "c1"], ["cp1253", "c1"], ["1253", "c1"],
];
const text = ([label, bytes]) => {
  const body = Buffer.from(bytes, "hex");
  try {
    return new TextDecoder(label ?? "utf-8").decode(body);
  } catch {
    return new TextDecoder("utf-8").decode(body);
  }
};

const pages = [];
for (const base of BASES) for (const html of base === BASES[0] ? PAGES : PAGES.filter((p) => p.includes("href"))) {
  let made;
  try {
    made = htmlText(html, base);
  } catch (error) {
    made = { throws: String(error.message) };
  }
  pages.push({ html, base, ...made });
}
void BASE;

const out = {
  addresses: ADDRESSES.map((address) => [address, publicAddress(address)]),
  pages,
  urls: URLS.map((pair) => ({ given: pair[0], base: pair[1], url: url(pair) })),
  texts: TEXTS.map((pair) => ({ label: pair[0], bytes: pair[1], text: text(pair) })),
};
const file = join(here, "..", "crates", "worktrail-core", "tests", "vectors", "web.json");
writeFileSync(file, JSON.stringify(out, null, 1) + "\n");
console.log(`${file}: ${out.addresses.length} addresses, ${out.pages.length} pages, ${out.urls.length} addresses of the web, ${out.texts.length} texts`);
