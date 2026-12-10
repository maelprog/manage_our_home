// « Importer un ticket » (#1043, `assets::Script::ReceiptImport`), chargé
// juste après le formulaire de /stocks/receipt (`stocks::receipt::form_page`).
// Sans JavaScript, le formulaire multipart part tel quel et le serveur dit
// ce qui ne va pas. Ici, en plus :
//
// - le fichier est vérifié sur l'appareil avant l'envoi (type, taille), avec
//   les messages que le formulaire porte (`data-message-type`,
//   `data-message-size`) : un fichier refusé ne part pas ;
// - un seul fichier part : en choisir un vide l'autre champ ;
// - une image est montrée en vignette, dessinée dans un `<canvas>` (la CSP
//   n'admet ni `blob:` ni `data:` en image) ; un PDF garde l'icône ;
// - la catégorie et le payeur par défaut n'apparaissent qu'une fois
//   « Importer aussi dans le budget » cochée ;
// - à l'envoi, la ligne d'état dit que la lecture est en cours et les champs
//   attendent (enhance.js met le bouton en attente).
(function () {
  "use strict";

  var form = document.querySelector("form[data-receipt]");
  if (!form) return;

  var TYPES = ["application/pdf", "image/png", "image/jpeg", "image/webp"];
  var EXTENSIONS = /\.(pdf|png|jpe?g|webp)$/i;
  var MAX = Number(form.getAttribute("data-max-bytes"));
  var inputs = form.querySelectorAll('input[type="file"]');
  var error = document.querySelector("[data-receipt-error]");
  // La vignette, la ligne du fichier et « Retirer le fichier » : enfants
  // directs de `.scan`, montrés et cachés ensemble.
  var preview = form.querySelectorAll("[data-receipt-preview]");
  var thumb = form.querySelector("[data-receipt-preview] .thumb");
  var kind = thumb.querySelector(".kind");
  var icon = thumb.querySelector(".icon");
  var line = form.querySelector("[data-receipt-file]");
  var status = form.querySelector("[data-receipt-status]");
  var box = form.querySelector("[data-receipt-budget]");
  var options = form.querySelector("[data-receipt-budget-options]");

  function say(message) {
    error.textContent = message;
    error.hidden = !message;
  }

  // 1,4 Mo ; 320 Ko.
  function size(bytes) {
    if (bytes < 1024 * 1024) return Math.max(1, Math.round(bytes / 1024)) + " Ko";
    return (bytes / (1024 * 1024)).toFixed(1).replace(".", ",") + " Mo";
  }

  function label(file) {
    var type = file.type || "";
    if (type === "application/pdf" || /\.pdf$/i.test(file.name)) return "PDF";
    if (type === "image/png" || /\.png$/i.test(file.name)) return "PNG";
    if (type === "image/webp" || /\.webp$/i.test(file.name)) return "WebP";
    return "JPEG";
  }

  function reveal(on) {
    Array.prototype.forEach.call(preview, function (el) {
      el.hidden = !on;
    });
  }

  function clearPreview() {
    shown += 1;
    reveal(false);
    clearCanvas();
    icon.style.display = "";
    kind.hidden = false;
    kind.textContent = "";
    line.textContent = "";
  }

  // Le fichier montré : une image encore en décodage quand un autre est
  // choisi, ou l'aperçu retiré, n'est pas dessinée.
  var shown = 0;

  function draw(file) {
    if (typeof window.createImageBitmap !== "function") return;
    var mine = shown;
    window
      .createImageBitmap(file)
      .then(function (bitmap) {
        if (mine !== shown || line.hidden) return;
        var side = 240;
        var k = Math.min(1, side / Math.max(bitmap.width, bitmap.height));
        var canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.round(bitmap.width * k));
        canvas.height = Math.max(1, Math.round(bitmap.height * k));
        canvas.getContext("2d").drawImage(bitmap, 0, 0, canvas.width, canvas.height);
        canvas.setAttribute("role", "img");
        canvas.setAttribute("aria-label", "Aperçu du ticket");
        if (bitmap.close) bitmap.close();
        clearCanvas();
        icon.style.display = "none";
        kind.hidden = true;
        thumb.insertBefore(canvas, thumb.firstChild);
      })
      .catch(function () {});
  }

  function clearCanvas() {
    var canvas = thumb.querySelector("canvas");
    if (canvas) thumb.removeChild(canvas);
  }

  function show(file) {
    clearPreview();
    var what = label(file);
    kind.textContent = what;
    // Un seul enfant : `.status` est un flex à espacement, le nom et sa
    // suite y seraient écartés.
    var text = document.createElement("span");
    var name = document.createElement("strong");
    name.textContent = file.name || "ticket";
    text.appendChild(name);
    text.appendChild(document.createTextNode(" · " + what + " · " + size(file.size)));
    line.appendChild(text);
    reveal(true);
    if (what !== "PDF") draw(file);
  }

  Array.prototype.forEach.call(inputs, function (input) {
    input.addEventListener("change", function () {
      var file = input.files && input.files[0];
      if (!file) {
        clearPreview();
        return;
      }
      var known = TYPES.indexOf(file.type) >= 0 || (!file.type && EXTENSIONS.test(file.name));
      var message = "";
      if (!known) message = form.getAttribute("data-message-type");
      else if (MAX && file.size > MAX)
        message = form
          .getAttribute("data-message-size")
          .replace("{size}", String(Math.ceil(file.size / (1024 * 1024))));
      if (message) {
        input.value = "";
        clearPreview();
        say(message);
        return;
      }
      say("");
      Array.prototype.forEach.call(inputs, function (other) {
        if (other !== input) other.value = "";
      });
      show(file);
    });
  });

  form.querySelector("[data-receipt-clear]").addEventListener("click", function () {
    Array.prototype.forEach.call(inputs, function (input) {
      input.value = "";
    });
    clearPreview();
    inputs[0].focus();
  });

  function budget() {
    if (box && options) options.hidden = !box.checked;
  }
  if (box) box.addEventListener("change", budget);
  budget();

  // À l'envoi : la ligne d'état parle, les champs attendent un tour plus
  // tard (désactivés tout de suite, ils ne partiraient pas).
  form.addEventListener("submit", function () {
    if (form.hasAttribute("data-busy")) return;
    status.classList.remove("sr-only");
    status.textContent = form.getAttribute("data-reading");
    setTimeout(function () {
      Array.prototype.forEach.call(form.querySelectorAll("input"), function (input) {
        input.disabled = true;
      });
    }, 0);
  });

  // Revenue par le bouton précédent, la page se remet en état.
  window.addEventListener("pageshow", function () {
    status.textContent = "";
    status.classList.add("sr-only");
    Array.prototype.forEach.call(form.querySelectorAll("input"), function (input) {
      input.disabled = false;
    });
  });
})();

// « Vérifier le ticket » (#1044, `stocks::review::page_body`), après le
// formulaire des lignes lues. Sans JavaScript, la phrase au-dessus
// d'« Importer » est celle du serveur, comptée au chargement. Ici :
//
// - elle se recompte quand une case, un mode, un prix ou la case du budget
//   change, avec les mots du serveur (`review::summary_text`), la ligne
//   ajoutée à la main comprise dès qu'elle a un nom, la remise du ticket
//   ôtée de la dépense (#1103) ;
// - tant qu'aucune ligne n'est cochée, « Importer » attend et la notice
//   « Toutes les lignes sont exclues » (`data-review-none`) se montre ;
// - à l'envoi, la ligne d'état dit que l'import est en cours.
(function () {
  "use strict";

  var form = document.querySelector("form[data-receipt-review]");
  if (!form) return;
  var summary = form.querySelector("[data-review-summary]");
  var status = form.querySelector("[data-review-status]");
  var submit = form.querySelector('button[type="submit"]');
  var box = form.querySelector("[data-review-budget]");
  var none = document.querySelector("[data-review-none]");
  // La remise du ticket (#1103), négative ou nulle, ôtée de la dépense.
  var discountField = form.querySelector('input[name="ticket_discount_cents"]');
  var discount = discountField ? Math.min(Number(discountField.value) || 0, 0) : 0;

  function plural(n) {
    return n > 1 ? "s" : "";
  }

  function euros(c) {
    return (c / 100).toFixed(2).replace(".", ",") + " €";
  }

  // Un prix lisible et au-dessus de zéro, en centimes ; sinon 0, qui ne
  // fait pas de dépense.
  function cents(field) {
    var text = field ? field.value.trim().replace(",", ".") : "";
    var n = text ? Number(text) : 0;
    return isFinite(n) && n > 0 ? Math.round(n * 100) : 0;
  }

  // Les dépenses qu'apps/api écrit une fois la remise ôtée
  // (`review::expenses_left`) : au prorata de leurs montants, les centimes
  // restants aux plus grands restes, le premier des restes égaux d'abord ;
  // une dépense ramenée à 0 n'est pas écrite. En BigInt : le produit d'un
  // montant par la remise dépasse les entiers exacts d'un Number.
  function expensesLeft(amounts, off) {
    var total = 0n;
    amounts.forEach(function (a) { total += BigInt(a); });
    if (!off || total === 0n) return amounts.length;
    var o = BigInt(-off);
    var shares = amounts.map(function (a, i) {
      var p = BigInt(a) * o;
      return { at: i, share: p / total, rest: p % total };
    });
    var left = o;
    shares.forEach(function (s) { left -= s.share; });
    shares
      .slice()
      .sort(function (x, y) {
        return x.rest === y.rest ? x.at - y.at : (y.rest > x.rest ? 1 : -1);
      })
      .slice(0, Number(left))
      .forEach(function (s) { s.share += 1n; });
    return shares.filter(function (s) {
      return BigInt(amounts[s.at]) - s.share > 0n;
    }).length;
  }

  function count() {
    var n = 0;
    var merged = 0;
    var amounts = [];
    var spent = 0;
    function priced(field) {
      var c = cents(field);
      if (c > 0) {
        amounts.push(c);
        spent += c;
      }
    }
    var boxes = form.querySelectorAll('input[name^="include."]');
    Array.prototype.forEach.call(boxes, function (include) {
      if (!include.checked) return;
      var i = include.name.slice("include.".length);
      n += 1;
      var mode =
        form.querySelector('input[name="mode.' + i + '"]:checked') ||
        form.querySelector('input[type="hidden"][name="mode.' + i + '"]');
      if (mode && mode.value === "merge") merged += 1;
      priced(form.querySelector('[name="price.' + i + '"]'));
    });
    var added = form.querySelector('input[name="name.new"]');
    if (added && added.value.trim()) {
      n += 1;
      priced(form.querySelector('[name="price.new"]'));
    }
    var text = "Rien à importer.";
    if (n) {
      var fresh = n - merged;
      text =
        n + " article" + plural(n) + " au stock (" +
        merged + " ajouté" + plural(merged) + " à une ligne existante, " +
        fresh + " nouvelle" + plural(fresh) + ")";
      if (box && box.checked) {
        // Au plus ce qui est dépensé, comme apps/api l'ôte des dépenses.
        var off = Math.max(discount, -spent);
        var expenses = expensesLeft(amounts, off);
        text +=
          " · " + expenses + " dépense" + plural(expenses) + ", " +
          euros(spent + off);
        if (off) text += " (remise carte de " + euros(-off) + " déduite)";
      }
    }
    summary.textContent = text;
    submit.disabled = !n;
    // Aucune ligne du tout (seulement des lignes non reconnues) n'est pas
    // « toutes exclues ».
    none.hidden = n > 0 || !boxes.length;
  }

  form.addEventListener("change", count);
  form.addEventListener("input", function (event) {
    var name = event.target.name || "";
    if (/^price\./.test(name) || name === "name.new") count();
  });
  count();

  form.addEventListener("submit", function () {
    if (form.hasAttribute("data-busy")) return;
    status.classList.remove("sr-only");
    status.textContent = form.getAttribute("data-importing");
  });

  window.addEventListener("pageshow", function () {
    status.textContent = "";
    status.classList.add("sr-only");
    count();
  });
})();
