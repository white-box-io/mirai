// browser_crawl: what the crawler needs from one loaded page.
async (input) => {
  const MAX_LINKS = 500;
  const navigation = performance.getEntriesByType('navigation')[0];
  const heading = document.querySelector('h1');
  const links = [...document.querySelectorAll('a[href]')].map((anchor) => anchor.href).filter((href) => /^https?:/i.test(href));
  return {
    url: location.href,
    title: document.title,
    h1: heading ? heading.innerText.trim().replace(/\s+/g, ' ').slice(0, 200) : '',
    status: navigation && navigation.responseStatus ? navigation.responseStatus : 0,
    links: [...new Set(links)].slice(0, MAX_LINKS),
  };
}
