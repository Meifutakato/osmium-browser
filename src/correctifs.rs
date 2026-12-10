//! Correctifs de sites : petits scripts qui contournent une limite de Servo sur un site précis,
//! en attendant que le moteur sache faire.

/// YouTube, page de résultats de recherche : les résultats sont bien chargés, mais leur bloc
/// (`ytd-two-column-search-results-renderer`) garde l'attribut `hidden`. YouTube ne l'enlève
/// qu'après une étape que Servo ne déclenche pas (fonctions encore absentes de Servo, comme
/// requestIdleCallback ou document.fonts). On l'enlève nous-mêmes quand des résultats sont là.
pub const SCRIPT_YOUTUBE: &str = r#"
(function () {
    if (window.__osmiumCorrectifYoutube) return;
    window.__osmiumCorrectifYoutube = true;
    function reveler() {
        if (location.pathname !== '/results') return;
        document.querySelectorAll('ytd-two-column-search-results-renderer[hidden]').forEach(function (bloc) {
            if (bloc.querySelector('ytd-video-renderer, ytd-item-section-renderer')) {
                bloc.removeAttribute('hidden');
            }
        });
    }
    reveler();
    new MutationObserver(reveler).observe(document.documentElement, {
        subtree: true, childList: true, attributes: true, attributeFilter: ['hidden']
    });
})();
"#;
