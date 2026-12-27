import type { Key } from '../i18n/en';

/** What someone can do with a file without a second thought, or not. */
export type Advice = 'keep' | 'care' | 'free';

/** Names that everyone meets one day and nobody explains. The first match wins. */
const files: [RegExp, string, Advice][] = [
  [/^\.htaccess$/, 'htaccess', 'keep'],
  [/^\.htpasswd$/, 'htpasswd', 'keep'],
  [/^\.env(\..+)?$/, 'env', 'keep'],
  [/^(wp-config|configuration|config|settings)\.(inc\.)?php$/, 'siteConfig', 'keep'],
  [/^(index|default|home)\.(html?|php|asp|aspx)$/, 'index', 'keep'],
  [/^(php)?info\.php$|^(test|install|setup|adminer)\.php$/, 'testPage', 'care'],
  [/^robots\.txt$/, 'robots', 'care'],
  [/^sitemap.*\.xml(\.gz)?$/, 'sitemap', 'care'],
  [/^(favicon|apple-touch-icon).*\.(ico|png|svg)$/, 'favicon', 'care'],
  [/^(manifest\.json|.+\.webmanifest)$/, 'webmanifest', 'care'],
  [/^(\.ds_store|thumbs\.db|ehthumbs\.db|desktop\.ini|\._.+)$/, 'leftBySystem', 'free'],
  [/^\.gitignore$|^\.gitattributes$|^\.gitmodules$/, 'gitFile', 'keep'],
  [/^package(-lock)?\.json$|^yarn\.lock$|^pnpm-lock\.yaml$/, 'npm', 'keep'],
  [/^composer\.(json|lock)$/, 'composer', 'keep'],
  [/^(dockerfile|(docker-)?compose\.ya?ml)$/, 'docker', 'keep'],
  [/^(\.user|php)\.ini$/, 'phpini', 'keep'],
  [/^authorized_keys$/, 'authorizedKeys', 'keep'],
  [/^known_hosts/, 'knownHosts', 'care'],
  [/^id_(rsa|ed25519|ecdsa|dsa)$|\.(ppk|pem|key)$/, 'privateKey', 'keep'],
  [/^\.(bash_history|zsh_history|mysql_history|lesshst|viminfo|wget-hsts)$/, 'shellHistory', 'free'],
  [/^\.(bashrc|bash_profile|bash_logout|profile|zshrc)$/, 'shellSettings', 'keep'],
  [/^readme/, 'readme', 'care'],
  [/^(license|licence|copying)/, 'license', 'keep'],
  [/^param\.(sfo|json)$/, 'paramSfo', 'keep'],
  [/^(eboot\.bin|.+\.(prx|sprx))$/, 'consoleProgram', 'keep'],
  [/^trophy\d*\.trp$/, 'trophies', 'keep'],
  [/^(icon0\.(png|dds)|pic[01]\.(png|dds)|snd0\.at9)$/, 'consolePicture', 'care'],
  [/^sdimg_|^savedata_/, 'saveImage', 'keep'],
  [/^app(-inst)?\.db$|^app_info\.db$/, 'consoleMenu', 'keep'],
  [/\.pkg$/, 'pkg', 'care'],
  [/\.(sql|dump)(\.gz|\.zip)?$/, 'databaseCopy', 'care'],
  [/\.(sqlite3?|db|mdb)$/, 'database', 'keep'],
  [/(^|[._-])error_?log|\.log(\.\d+)?(\.gz)?$|^access_log/, 'log', 'free'],
  [/\.(bak|old|orig|save)$|~$/, 'oldCopy', 'care'],
  [/\.(tmp|temp|part|crdownload|rivpart|swp)$/, 'unfinished', 'free'],
  [/\.(crt|cer|csr|pfx|p12)$/, 'certificate', 'keep'],
  [/\.min\.(js|css)$/, 'minified', 'keep'],
  [/\.(js|css)\.map$/, 'sourceMap', 'free'],
  [/\.(zip|7z|rar|tar|tgz|tar\.gz|gz|xz|bz2)$/, 'archive', 'care'],
  [/\.(woff2?|ttf|otf|eot)$/, 'font', 'keep'],
  [/\.(php|phtml)$/, 'php', 'keep'],
  [/\.css$/, 'css', 'keep'],
  [/\.m?js$/, 'script', 'keep'],
  [/\.(json|ya?ml|toml|ini|conf|cfg)$/, 'settings', 'keep'],
  [/\.(sh|bash|bat|cmd|ps1)$/, 'commands', 'care'],
  [/\.(iso|img)$/, 'diskImage', 'care'],
];

const folders: [RegExp, string, Advice][] = [
  [/^\.git$/, 'git', 'keep'],
  [/^node_modules$/, 'nodeModules', 'care'],
  [/^vendor$/, 'vendor', 'keep'],
  [/^\.ssh$/, 'sshFolder', 'keep'],
  [/^\.well-known$/, 'wellKnown', 'keep'],
  [/^(public_html|www|htdocs|httpdocs)$/, 'siteRoot', 'keep'],
  [/^cgi-bin$/, 'cgiBin', 'care'],
  [/^wp-(admin|includes)$/, 'wpCore', 'keep'],
  [/^wp-content$/, 'wpContent', 'keep'],
  [/^\.?cache$/, 'cache', 'free'],
  [/^(tmp|temp)$/, 'temporary', 'free'],
  [/^\.rivftp-trash$/, 'ourTrash', 'free'],
  [/^\.(trash.*|recycle|@__thumb)$|^#recycle$|^\$recycle\.bin$/, 'trash', 'free'],
  [/^sce_sys$/, 'sceSys', 'keep'],
  [/^(savedata|savedata_meta|savedata_prospero)$/, 'consoleSaves', 'keep'],
  [/^__macosx$/, 'leftBySystem', 'free'],
];

export function aboutName(name: string, folder: boolean): { text: Key; advice: Advice } | null {
  const hit = (folder ? folders : files).find(([pattern]) => pattern.test(name.toLowerCase()));
  return hit ? { text: `about_${hit[1]}` as Key, advice: hit[2] } : null;
}

/** Every text this file can ask for, so that a test finds the ones that nobody wrote. */
export const aboutKeys = [...new Set([...files, ...folders].map(([, id]) => `about_${id}`))];
