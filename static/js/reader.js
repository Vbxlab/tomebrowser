/*
 * TomeBrowser — Logique côté client pour le lecteur
 * T032 : EPUB (epub.js), PDF (pdf.js), formats non supportés, sauvegarde périodique
 */

(function () {
    "use strict";

    // --- Récupération des données depuis le template ---
    var page = document.getElementById("reader-page");
    if (!page) return;

    var filePath = page.dataset.filePath;
    var fileFormat = page.dataset.fileFormat;
    var savedProgress = parseFloat(page.dataset.progress) || 0.0;
    var savedCfi = page.dataset.progressCfi || "";

    var fileUrl = "/api/file?path=" + encodeURIComponent(filePath);
    var progressUrl = "/api/progress";
    var saveInterval = 5000; // 5 secondes

    var errorDiv = document.getElementById("reader-error");

    function showError(msg) {
        if (errorDiv) {
            if (msg) errorDiv.querySelector("p").textContent = "⚠️ " + msg;
            errorDiv.style.display = "block";
        }
        console.error("[TomeBrowser Reader]", msg || "Erreur de chargement");
    }

    function hideError() {
        if (errorDiv) errorDiv.style.display = "none";
    }

    // --- Sauvegarde périodique de la progression ---

    function saveProgress(data) {
        fetch(progressUrl, {
            method: "POST",
            headers: { "Content-Type": "application/json", "X-Requested-With": "XMLHttpRequest" },
            body: JSON.stringify(data),
        }).catch(function (err) {
            console.warn("[TomeBrowser] Erreur sauvegarde progression:", err);
        });
    }

    // ===================================================================
    // EPUB — epub.js
    // ===================================================================

    function initEpub() {
        var epubDiv = document.getElementById("epub-reader");
        if (!epubDiv) return;

        // Vérifier que epub.js est chargé
        if (typeof ePub === "undefined") {
            epubDiv.innerHTML = '<p class="reader-loading">Le moteur de lecture EPUB (epub.js) n\'est pas encore installé. Vous pouvez <a href="' + fileUrl + '&download=1">télécharger le fichier</a> en attendant.</p>';
            return;
        }

        hideError();

        try {
            var book = ePub(fileUrl, { restorePath: true });
            var rendition = book.renderTo(epubDiv, {
                width: "100%",
                height: "100%",
                spread: "none",
                allowScriptedContent: false,
            });

            // Fond écru + texte sombre dans le cadre de lecture
            try {
                rendition.themes.default({
                    body: { background: "#f7f2e8 !important", color: "#2b2620 !important" },
                    a: { color: "#1f4fa8 !important" },
                    "*": { background: "transparent !important" },
                });
            } catch (e) { /* style cosmétique, on ignore l'échec */ }

            // Restauration de la position
            var displayTarget = savedCfi ? savedCfi : undefined;

            rendition.display(displayTarget).then(function () {
                // Masquer le message de chargement
                var loading = epubDiv.querySelector(".reader-loading");
                if (loading) loading.style.display = "none";

                // Activer les boutons de navigation
                var prevBtn = document.getElementById("reader-prev");
                var nextBtn = document.getElementById("reader-next");
                if (prevBtn) prevBtn.disabled = false;
                if (nextBtn) nextBtn.disabled = false;

                // Navigation
                if (prevBtn) {
                    prevBtn.addEventListener("click", function () {
                        rendition.prev();
                    });
                }
                if (nextBtn) {
                    nextBtn.addEventListener("click", function () {
                        rendition.next();
                    });
                }
            }).catch(function (err) {
                showError("Impossible d'afficher le livre EPUB : " + (err.message || err));
            });

            // Sauvegarde périodique du CFI
            var currentCfi = savedCfi;

            rendition.on("relocated", function (location) {
                if (location && location.start && location.start.cfi) {
                    currentCfi = location.start.cfi;
                }
            });

            setInterval(function () {
                if (currentCfi) {
                    saveProgress({
                        file_path: filePath,
                        progress_cfi: currentCfi,
                        progress: 0.0,
                    });
                }
            }, saveInterval);

            // Gestion des erreurs de chargement
            book.on("openFailed", function (err) {
                showError("Échec d'ouverture du fichier EPUB : " + (err.message || err));
            });

        } catch (err) {
            showError("Erreur d'initialisation du lecteur EPUB : " + (err.message || err));
        }
    }

    // ===================================================================
    // PDF — pdf.js
    // ===================================================================

    function initPdf() {
        var canvas = document.getElementById("pdf-reader");
        var loadingMsg = document.getElementById("pdf-loading");
        if (!canvas) return;

        // Vérifier que pdf.js est chargé
        if (typeof pdfjsLib === "undefined") {
            if (loadingMsg) {
                loadingMsg.textContent = "Le moteur de lecture PDF (pdf.js) n'est pas encore installé. Vous pouvez télécharger le fichier en attendant.";
            }
            return;
        }

        hideError();

        // Configurer le worker (sera ajouté plus tard avec pdf.js)
        if (pdfjsLib.GlobalWorkerOptions) {
            pdfjsLib.GlobalWorkerOptions.workerSrc = "/static/js/pdf.worker.min.js";
        }

        var currentPage = 1;
        var totalPages = 0;
        var pdfDoc = null;
        var scale = 1.0;
        var context = canvas.getContext("2d");

        var prevBtn = document.getElementById("reader-prev");
        var nextBtn = document.getElementById("reader-next");
        var zoomInBtn = document.getElementById("reader-zoom-in");
        var zoomOutBtn = document.getElementById("reader-zoom-out");
        var zoomLevelSpan = document.getElementById("reader-zoom-level");
        var currentPageSpan = document.getElementById("pdf-current-page");
        var totalPagesSpan = document.getElementById("pdf-total-pages");

        function renderPage(page) {
            var viewport = page.getViewport({ scale: scale });
            canvas.height = viewport.height;
            canvas.width = viewport.width;

            page.render({ canvasContext: context, viewport: viewport }).promise.then(function () {
                if (loadingMsg) loadingMsg.style.display = "none";
            }).catch(function (err) {
                showError("Erreur de rendu de la page : " + (err.message || err));
            });

            if (currentPageSpan) currentPageSpan.textContent = currentPage;
            if (totalPagesSpan) totalPagesSpan.textContent = totalPages;
            if (zoomLevelSpan) zoomLevelSpan.textContent = Math.round(scale * 100) + "%";
        }

        function updatePage() {
            if (!pdfDoc) return;
            pdfDoc.getPage(currentPage).then(function (page) {
                renderPage(page);
            }).catch(function (err) {
                showError("Impossible de charger la page " + currentPage + " : " + (err.message || err));
            });
        }

        pdfjsLib.getDocument(fileUrl).promise.then(function (doc) {
            pdfDoc = doc;
            totalPages = doc.numPages;

            // Restauration de la position
            if (savedProgress > 0.0 && savedProgress <= 1.0) {
                currentPage = Math.max(1, Math.ceil(savedProgress * totalPages));
            }

            // Activer les boutons
            if (prevBtn) prevBtn.disabled = false;
            if (nextBtn) nextBtn.disabled = false;
            if (zoomInBtn) zoomInBtn.disabled = false;
            if (zoomOutBtn) zoomOutBtn.disabled = false;

            updatePage();
        }).catch(function (err) {
            showError("Échec d'ouverture du fichier PDF : " + (err.message || err));
        });

        // Navigation
        if (prevBtn) {
            prevBtn.addEventListener("click", function () {
                if (currentPage > 1 && pdfDoc) {
                    currentPage--;
                    updatePage();
                }
            });
        }
        if (nextBtn) {
            nextBtn.addEventListener("click", function () {
                if (currentPage < totalPages && pdfDoc) {
                    currentPage++;
                    updatePage();
                }
            });
        }

        // Zoom
        if (zoomInBtn) {
            zoomInBtn.addEventListener("click", function () {
                scale = Math.min(scale + 0.25, 3.0);
                updatePage();
            });
        }
        if (zoomOutBtn) {
            zoomOutBtn.addEventListener("click", function () {
                scale = Math.max(scale - 0.25, 0.5);
                updatePage();
            });
        }

        // Sauvegarde périodique
        setInterval(function () {
            if (pdfDoc && totalPages > 0) {
                saveProgress({
                    file_path: filePath,
                    progress: currentPage / totalPages,
                });
            }
        }, saveInterval);
    }

    // ===================================================================
    // Format non supporté — rien à faire, le template gère l'affichage
    // ===================================================================

    function initOther() {
        // Le template affiche déjà le message + lien de téléchargement
        // Rien à faire en JS
    }

    // --- Initialisation selon le format ---
    document.addEventListener("DOMContentLoaded", function () {
        switch (fileFormat) {
            case "epub":
                initEpub();
                break;
            case "pdf":
                initPdf();
                break;
            default:
                initOther();
                break;
        }
    });

    // Navigation clavier (précédent/suivant avec flèches)
    document.addEventListener("keydown", function (e) {
        var prevBtn = document.getElementById("reader-prev");
        var nextBtn = document.getElementById("reader-next");
        if (!prevBtn || !nextBtn) return;

        if (e.key === "ArrowLeft" && !prevBtn.disabled) {
            prevBtn.click();
        } else if (e.key === "ArrowRight" && !nextBtn.disabled) {
            nextBtn.click();
        }
    });

})();