// browser_tech_stack: frameworks, libraries, CMS, analytics and hosting, each with the evidence that showed it.
async (input) => {
  const found = new Map();
  const note = (name, category, evidence) => {
    if (!found.has(name)) found.set(name, { name, category, evidence: [] });
    const entry = found.get(name);
    if (!entry.evidence.includes(evidence)) entry.evidence.push(evidence);
  };
  const global = (path) => path.split('.').reduce((object, key) => (object === null || object === undefined ? undefined : object[key]), window);
  const hasGlobal = (path) => {
    try {
      return global(path) !== undefined;
    } catch (error) {
      return false;
    }
  };
  const exists = (selector) => !!document.querySelector(selector);

  const resourceAddresses = () => {
    const addresses = [...document.querySelectorAll('script[src], link[href]')].map((element) => element.src || element.href);
    for (const entry of performance.getEntriesByType('resource')) addresses.push(entry.name);
    return [...new Set(addresses)];
  };
  const addresses = resourceAddresses();

  const GLOBAL_SIGNALS = [
    ['React', 'framework', 'React'],
    ['Vue', 'framework', 'Vue'],
    ['__VUE__', 'framework', 'Vue'],
    ['__NEXT_DATA__', 'framework', 'Next.js'],
    ['__NUXT__', 'framework', 'Nuxt'],
    ['$nuxt', 'framework', 'Nuxt'],
    ['ng', 'framework', 'Angular'],
    ['getAllAngularRootElements', 'framework', 'Angular'],
    ['angular', 'framework', 'AngularJS'],
    ['jQuery', 'library', 'jQuery'],
    ['Alpine', 'library', 'Alpine.js'],
    ['htmx', 'library', 'htmx'],
    ['bootstrap', 'css framework', 'Bootstrap'],
    ['Shopify', 'platform', 'Shopify'],
    ['Webflow', 'platform', 'Webflow'],
    ['wixBiSession', 'platform', 'Wix'],
    ['gtag', 'analytics', 'Google Analytics / gtag'],
    ['ga', 'analytics', 'Google Analytics'],
    ['google_tag_manager', 'analytics', 'Google Tag Manager'],
    ['fbq', 'analytics', 'Meta Pixel'],
    ['hj', 'analytics', 'Hotjar'],
    ['plausible', 'analytics', 'Plausible'],
    ['_paq', 'analytics', 'Matomo'],
  ];
  for (const [path, category, name] of GLOBAL_SIGNALS) {
    if (hasGlobal(path)) note(name, category, 'window.' + path);
  }
  if (hasGlobal('jQuery.fn.jquery')) note('jQuery', 'library', 'version ' + global('jQuery.fn.jquery'));
  if (hasGlobal('React.version')) note('React', 'framework', 'version ' + global('React.version'));
  if (hasGlobal('Vue.version')) note('Vue', 'framework', 'version ' + global('Vue.version'));

  const DOM_SIGNALS = [
    ['[data-reactroot], #__next, #root[data-reactroot]', 'framework', 'React', 'React root element'],
    ['#__next', 'framework', 'Next.js', '#__next element'],
    ['#__nuxt, #__layout', 'framework', 'Nuxt', 'Nuxt root element'],
    ['[ng-version]', 'framework', 'Angular', 'ng-version attribute'],
    ['[ng-app], [data-ng-app]', 'framework', 'AngularJS', 'ng-app attribute'],
    ['[data-v-app], [data-server-rendered]', 'framework', 'Vue', 'Vue marker attribute'],
    ['astro-island, [data-astro-cid]', 'framework', 'Astro', 'Astro element'],
    ['#___gatsby', 'framework', 'Gatsby', '#___gatsby element'],
    ['[x-data]', 'library', 'Alpine.js', 'x-data attribute'],
    ['[hx-get], [hx-post]', 'library', 'htmx', 'hx- attribute'],
    ['html[data-wf-page]', 'platform', 'Webflow', 'data-wf-page attribute'],
    ['link[rel="https://api.w.org/"]', 'cms', 'WordPress', 'REST API link'],
  ];
  for (const [selector, category, name, evidence] of DOM_SIGNALS) {
    if (exists(selector)) note(name, category, evidence);
  }
  for (const element of [...document.querySelectorAll('body *')].slice(0, 400)) {
    const keys = Object.keys(element);
    if (keys.some((key) => key.startsWith('__reactFiber$') || key.startsWith('__reactContainer$'))) note('React', 'framework', 'React fiber on <' + element.tagName.toLowerCase() + '>');
    if (element.__vue_app__ || element.__vue__) note('Vue', 'framework', 'Vue instance on <' + element.tagName.toLowerCase() + '>');
    if (keys.some((key) => key.startsWith('__svelte'))) note('Svelte', 'framework', '__svelte on <' + element.tagName.toLowerCase() + '>');
  }

  const classNames = new Set();
  for (const element of [...document.querySelectorAll('[class]')].slice(0, 1500)) element.classList.forEach((name) => classNames.add(name));
  const classList = [...classNames];
  const countMatching = (pattern) => classList.filter((name) => pattern.test(name)).length;
  if (countMatching(/^svelte-[a-z0-9]+$/) > 0) note('Svelte', 'framework', 'svelte-* classes');
  const tailwindClasses = countMatching(/^(?:[a-z]+:)*(?:flex|grid|hidden|block|items-center|justify-between|rounded(?:-\w+)?|(?:p|px|py|m|mx|my|mt|mb|gap)-\d+|text-(?:xs|sm|base|lg|xl|\dxl)|font-(?:bold|medium|semibold)|bg-\w+-\d{2,3}|text-\w+-\d{2,3})$/);
  if (tailwindClasses >= 8) note('Tailwind CSS', 'css framework', tailwindClasses + ' utility class names');
  if (getComputedStyle(document.documentElement).getPropertyValue('--tw-ring-offset-width') !== '') note('Tailwind CSS', 'css framework', '--tw-* custom properties');
  const bootstrapClasses = countMatching(/^(?:container(?:-fluid)?|row|col-(?:sm|md|lg|xl)-\d+|btn-(?:primary|secondary)|navbar(?:-expand-lg)?|d-flex)$/);
  if (bootstrapClasses >= 4) note('Bootstrap', 'css framework', bootstrapClasses + ' grid, button or navbar class names');

  const ADDRESS_SIGNALS = [
    [/\/_next\//, 'framework', 'Next.js'],
    [/\/_nuxt\//, 'framework', 'Nuxt'],
    [/\/wp-content\/|\/wp-includes\//, 'cms', 'WordPress'],
    [/cdn\.shopify\.com/, 'platform', 'Shopify'],
    [/webflow\.(?:com|io)|assets-global\.website-files\.com/, 'platform', 'Webflow'],
    [/parastorage\.com/, 'platform', 'Wix'],
    [/squarespace(?:-cdn)?\.com/, 'platform', 'Squarespace'],
    [/jquery[.-]?\d*[^/]*\.js/i, 'library', 'jQuery'],
    [/bootstrap[^/]*\.(?:css|js)/i, 'css framework', 'Bootstrap'],
    [/tailwind/i, 'css framework', 'Tailwind CSS'],
    [/googletagmanager\.com\/gtm\.js/, 'analytics', 'Google Tag Manager'],
    [/googletagmanager\.com\/gtag\/js|google-analytics\.com/, 'analytics', 'Google Analytics / gtag'],
    [/connect\.facebook\.net.*fbevents/, 'analytics', 'Meta Pixel'],
    [/static\.hotjar\.com/, 'analytics', 'Hotjar'],
    [/plausible\.io/, 'analytics', 'Plausible'],
    [/cdn\.segment\.com/, 'analytics', 'Segment'],
    [/js\.stripe\.com/, 'payments', 'Stripe'],
    [/fonts\.googleapis\.com/, 'fonts', 'Google Fonts'],
    [/use\.typekit\.net/, 'fonts', 'Adobe Fonts'],
  ];
  for (const address of addresses) {
    for (const [pattern, category, name] of ADDRESS_SIGNALS) {
      if (pattern.test(address)) note(name, category, address.slice(0, 120));
    }
  }

  const generatorMeta = document.querySelector('meta[name="generator" i]');
  const generator = generatorMeta ? generatorMeta.content : '';
  const GENERATORS = ['WordPress', 'Drupal', 'Joomla', 'Webflow', 'Wix', 'Squarespace', 'Ghost', 'Hugo', 'Jekyll', 'Gatsby', 'Astro', 'Shopify', 'Elementor', 'Divi'];
  for (const name of GENERATORS) {
    if (generator.toLowerCase().includes(name.toLowerCase())) note(name, 'generator', 'meta generator: ' + generator);
  }

  const HEADER_NAMES = ['server', 'x-powered-by', 'via', 'x-generator', 'cf-ray', 'x-vercel-id', 'x-nf-request-id', 'x-shopify-stage', 'x-wix-request-id', 'x-github-request-id', 'x-amz-cf-id', 'x-drupal-cache', 'x-cache'];
  const HEADER_HOSTS = { 'cf-ray': 'Cloudflare', 'x-vercel-id': 'Vercel', 'x-nf-request-id': 'Netlify', 'x-github-request-id': 'GitHub Pages', 'x-amz-cf-id': 'Amazon CloudFront', 'x-shopify-stage': 'Shopify', 'x-wix-request-id': 'Wix', 'x-drupal-cache': 'Drupal' };
  const headers = {};
  try {
    const response = await fetch(location.href, { method: 'HEAD', credentials: 'include' });
    for (const name of HEADER_NAMES) {
      const value = response.headers.get(name);
      if (!value) continue;
      headers[name] = value;
      if (HEADER_HOSTS[name]) note(HEADER_HOSTS[name], 'hosting', 'response header ' + name);
    }
    if (/php/i.test(headers['x-powered-by'] || '')) note('PHP', 'language', 'x-powered-by: ' + headers['x-powered-by']);
    if (/express/i.test(headers['x-powered-by'] || '')) note('Express', 'framework', 'x-powered-by: ' + headers['x-powered-by']);
  } catch (error) {
    headers.error = 'response headers not readable';
  }

  return { url: location.href, generator, technologies: [...found.values()], headers };
}
