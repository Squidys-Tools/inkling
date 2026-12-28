// Runs with the bootstrap, before the page itself starts loading: asks the backend
// for the library's first page of cards, so the answer is waiting when the library
// view first asks (apps/renderer/src/library/connection.ts takes it from here).
// The same request as the view's own, in Connect's JSON encoding.
(() => {
  const bootstrap = window.__INKLING_BOOTSTRAP__;
  if (window.top !== window || !bootstrap?.rpcBaseUrl || !bootstrap.pairingToken) return;
  window.__INKLING_FIRST_CARDS__ = fetch(
    `${bootstrap.rpcBaseUrl}/dev.getinkling.v1.LibraryService/ListCards`,
    {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "Connect-Protocol-Version": "1",
        Authorization: `Bearer ${bootstrap.pairingToken}`,
        "X-Inkling-Client": "desktop",
      },
      body: JSON.stringify({ scope: { active: true }, limit: 100 }),
    },
  )
    .then((response) => (response.ok ? response.json() : null))
    .catch(() => null);
})();
