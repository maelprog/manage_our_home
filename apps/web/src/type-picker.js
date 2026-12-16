// « Type d'article » (#1135, `assets::Script::TypePicker`), chargé juste
// après le formulaire de /stocks/new et de /stocks/:id/edit
// (`stocks::item_type::type_field`). Sans JavaScript, le champ est un texte
// avec la `<datalist>` du serveur, qui lit le nom envoyé. Ici, le champ
// devient une liste déroulante à choix unique avec recherche :
//
// - la frappe interroge `POST /stocks/types` (`data-search`) ; la liste
//   montre « Non alimentaire » en tête, toujours, puis les types trouvés,
//   la partie trouvée soulignée, ou ce qu'il faut faire quand rien ne
//   répond ;
// - ↓ ouvre et descend, ↑ monte, Début et Fin, Entrée choisit, Échap ferme
//   et rend la valeur d'avant la frappe ; le focus reste dans le champ
//   (`aria-activedescendant`). Après une frappe, l'option active est le
//   premier type trouvé : Entrée le choisit, « Non alimentaire » ne se
//   choisit qu'aux flèches ou au pointeur ; tant que rien n'est trouvé,
//   Entrée n'envoie pas le formulaire ;
// - le choix remplit le champ et l'id caché `item_type_tag` ; ✕ vide les
//   deux, ▾ ouvre la liste ; quitter le champ garde le type choisi, ou
//   celui dont le nom a été tapé en entier ;
// - la zone `aria-live` dit le nombre de résultats, la recherche en cours,
//   le type choisi.
//
// « Vérifier le ticket » (#1136, `stocks::review`) et « Réception des
// courses » (#1137, `grocery_list::reception`) en portent un par ligne,
// numéroté comme elle (`item_type.3`, `item_type_tag.3`) : chacun vit à
// part, et dit ce qu'il faut faire quand la recherche ne répond pas
// (`data-unavailable`). L'événement `type-reset` sur un champ le vide sans
// y mettre le focus (l'ajout d'une ligne annulé, `receipt-import.js`).
//
// Un champ qui porte `data-propose` (#1138 : l'ajout d'un article, le scan,
// la ligne ajoutée à la main au ticket) propose un type quand le nom
// (`data-propose-from`, le `name` du champ du formulaire) change : il
// demande `POST /stocks/types/proposal` pour la famille
// (`data-propose-group`) et met dans le champ le type rendu, avec sa note
// « à confirmer ». Seulement tant que le champ est vide ou tient encore le
// type proposé : un type choisi, ou un champ vidé par ✕, n'est jamais
// remplacé.
(function () {
  "use strict";

  Array.prototype.forEach.call(document.querySelectorAll("[data-type-picker]"), picker);

  function picker(root) {
    var input = root.querySelector('input[name^="item_type"]:not([type="hidden"])');
    var hidden = root.querySelector('input[type="hidden"][name^="item_type_tag"]');
    var toggle = root.querySelector("[data-type-toggle]");
    var clear = root.querySelector("[data-type-clear]");
    var list = root.querySelector("[role=listbox]");
    var live = root.querySelector("[aria-live]");
    var tick = root.querySelector("template[data-type-tick]");
    var url = root.getAttribute("data-search");
    if (!input || !hidden || !toggle || !clear || !list || !live || !tick || !url) return;
    var unavailable =
      root.getAttribute("data-unavailable") ||
      "La recherche est indisponible. Réessayez, ou enregistrez sans type : vous pourrez le poser plus tard sur la fiche.";

    var NON_FOOD = { label: "Non alimentaire", tag: "non-food", note: "ni aliment ni ingrédient" };
    var LONG = 40;
    var MAX_QUERY = 128;
    var MAX_NAME = 200;

    // Ce qui est choisi : ce que le champ tient à l'ouverture — sans id, un
    // nom renvoyé en erreur, gardé tel quel jusqu'à ce qu'on le change.
    var chosen = { label: input.value, tag: hidden.value };
    var query = "";
    var open = false;
    var cur = -1;
    var moved = false; // les flèches ont déplacé l'option active depuis la frappe
    var phase = "idle"; // idle | loading | ok | error
    var results = [];
    var timer = 0;
    var asked = 0;
    // Le type proposé d'après le nom (#1138) que le champ tient encore : à
    // l'ouverture, celui que le serveur a mis avec sa note.
    var proposed = chosen.tag && root.querySelector("[data-type-note]") ? chosen : null;
    var declined = false; // ✕ : plus de proposition jusqu'au `type-reset`

    input.removeAttribute("list");
    input.setAttribute("role", "combobox");
    input.setAttribute("aria-autocomplete", "list");
    input.setAttribute("aria-expanded", "false");
    input.setAttribute("aria-controls", list.id);

    function fold(s) {
      return s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
    }

    function options() {
      var out = [NON_FOOD];
      if (phase === "ok") out = out.concat(results);
      return out;
    }

    // Le libellé, la partie qui répond à la frappe dans un `<mark>`, accents
    // et casse mis à part.
    function labelled(parent, label) {
      var q = fold(query.trim());
      var folded = "";
      var at = [];
      for (var i = 0; i < label.length; i++) {
        var f = fold(label[i]);
        for (var k = 0; k < f.length; k++) at.push(i);
        folded += f;
      }
      var start = q ? folded.indexOf(q) : -1;
      if (start < 0) {
        parent.appendChild(document.createTextNode(label));
        return;
      }
      var from = at[start];
      var to = at[start + q.length - 1] + 1;
      var mark = document.createElement("mark");
      mark.textContent = label.slice(from, to);
      parent.appendChild(document.createTextNode(label.slice(0, from)));
      parent.appendChild(mark);
      parent.appendChild(document.createTextNode(label.slice(to)));
    }

    function message(text, kind) {
      var li = document.createElement("li");
      li.className = kind ? "combo-msg " + kind : "combo-msg";
      li.setAttribute("role", "presentation");
      if (phase === "loading") {
        var spin = document.createElement("span");
        spin.className = "spin";
        spin.setAttribute("aria-hidden", "true");
        li.appendChild(spin);
      }
      li.appendChild(document.createTextNode(text));
      list.appendChild(li);
    }

    function render() {
      list.replaceChildren();
      input.setAttribute("aria-expanded", open ? "true" : "false");
      toggle.setAttribute("aria-expanded", open ? "true" : "false");
      if (!open) {
        list.hidden = true;
        input.removeAttribute("aria-activedescendant");
        return;
      }
      options().forEach(function (o, i) {
        var li = document.createElement("li");
        li.id = list.id + "-o" + i;
        li.setAttribute("role", "option");
        li.setAttribute("data-i", String(i));
        var selected = o.tag === chosen.tag;
        li.setAttribute("aria-selected", selected ? "true" : "false");
        if (i === cur) li.className = "cur";
        if (selected) li.appendChild(tick.content.cloneNode(true));
        var text = document.createElement("span");
        if (o === NON_FOOD) text.textContent = o.label;
        else labelled(text, o.label);
        li.appendChild(text);
        if (o.note) {
          var note = document.createElement("span");
          note.className = "muted";
          note.textContent = o.note;
          li.appendChild(note);
        }
        list.appendChild(li);
        if (i === 0) {
          var sep = document.createElement("li");
          sep.className = "sep";
          sep.setAttribute("role", "presentation");
          list.appendChild(sep);
        }
      });
      if (phase === "idle") message("Tapez le nom d'un aliment pour chercher un type.");
      else if (phase === "loading") message("Recherche…");
      else if (phase === "error") message(unavailable, "err");
      else if (!results.length)
        message("Aucun type pour « " + query.trim() + " ». Essayez un mot plus court, ou laissez le champ vide.");
      list.hidden = false;
      var on = cur >= 0 && document.getElementById(list.id + "-o" + cur);
      if (on) {
        input.setAttribute("aria-activedescendant", on.id);
        if (on.scrollIntoView) on.scrollIntoView({ block: "nearest" });
      } else input.removeAttribute("aria-activedescendant");
    }

    // ▾ sur un champ vide, ✕ dès qu'il tient quelque chose.
    function ends() {
      var filled = input.value !== "";
      clear.hidden = !filled;
      toggle.hidden = filled;
      input.classList.toggle("picked", !!chosen.tag && input.value === chosen.label);
    }

    // Le libellé complet sous le champ, quand le champ le coupe.
    function full() {
      var line = root.querySelector("[data-type-full]");
      if (chosen.label.length <= LONG || input.value !== chosen.label) {
        if (line) line.remove();
        return;
      }
      if (!line) {
        line = document.createElement("span");
        line.setAttribute("data-type-full", "");
        root.querySelector(".tbox").after(line);
      }
      line.replaceChildren();
      var lead = document.createElement("span");
      lead.className = "muted";
      lead.textContent = "Type choisi :";
      line.appendChild(lead);
      line.appendChild(document.createTextNode(" " + chosen.label));
    }

    function say(text) {
      live.textContent = text;
    }

    // Ce que dit le champ : la note du scan et l'erreur du serveur portent
    // sur la valeur d'avant.
    function settled() {
      var note = root.querySelector("[data-type-note]");
      if (note) note.hidden = true;
      var error = root.querySelector(".field-error");
      if (error) error.hidden = true;
      input.removeAttribute("aria-invalid");
    }

    function close() {
      open = false;
      cur = -1;
      render();
    }

    function choose(i) {
      var o = options()[i];
      if (!o) return;
      chosen = { label: o.label, tag: o.tag };
      proposed = null;
      input.value = o.label;
      hidden.value = o.tag;
      query = "";
      phase = "idle";
      settled();
      close();
      ends();
      full();
      say("Type choisi : " + o.label);
    }

    function restore() {
      input.value = chosen.label;
      hidden.value = chosen.tag;
      query = "";
      phase = "idle";
      ends();
      full();
    }

    function search() {
      var term = query.trim();
      var mine = ++asked;
      if (!term) {
        phase = "idle";
        results = [];
        render();
        return;
      }
      phase = "loading";
      say("Recherche en cours");
      render();
      fetch(url, {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/x-www-form-urlencoded" },
        body: "q=" + encodeURIComponent(term.slice(0, MAX_QUERY))
      })
        .then(function (answer) {
          if (!answer.ok) throw new Error(answer.status);
          return answer.json();
        })
        .then(function (body) {
          if (mine !== asked) return;
          results = (body && body.results) || [];
          phase = "ok";
          if (!moved) cur = results.length ? 1 : -1;
          else if (cur >= options().length) cur = 0;
          render();
          var n = results.length;
          say(n === 0 ? "Aucun résultat pour « " + term + " »" : n + (n > 1 ? " résultats" : " résultat"));
        })
        .catch(function () {
          if (mine !== asked) return;
          phase = "error";
          results = [];
          render();
          say("La recherche est indisponible");
        });
    }

    input.addEventListener("input", function () {
      query = input.value;
      hidden.value = "";
      open = true;
      cur = query.trim() ? -1 : 0;
      moved = false;
      settled();
      ends();
      full();
      clearTimeout(timer);
      if (query.trim()) {
        phase = "loading";
        render();
        timer = setTimeout(search, 250);
      } else search();
    });

    input.addEventListener("keydown", function (event) {
      var n = options().length;
      if (/^(Arrow(Down|Up)|Home|End)$/.test(event.key)) moved = true;
      if (event.key === "ArrowDown") {
        if (!open) {
          open = true;
          cur = 0;
        } else cur = (cur + 1) % n;
      } else if (event.key === "ArrowUp" && open) cur = (cur - 1 + n) % n;
      else if (event.key === "Home" && open) cur = 0;
      else if (event.key === "End" && open) cur = n - 1;
      else if (event.key === "Enter" && open && cur >= 0) {
        event.preventDefault();
        choose(cur);
        return;
      } else if (event.key === "Enter" && open && query.trim()) {
        // La recherche n'a encore rien trouvé : pas d'envoi à moitié tapé.
        event.preventDefault();
        return;
      } else if (event.key === "Escape" && open) {
        event.preventDefault();
        event.stopPropagation();
        close();
        restore();
        return;
      } else return;
      event.preventDefault();
      render();
    });

    // Une pression sur une option garde le focus dans le champ.
    list.addEventListener("mousedown", function (event) {
      event.preventDefault();
    });
    list.addEventListener("click", function (event) {
      var li = event.target.closest("[role=option]");
      if (li) choose(Number(li.getAttribute("data-i")));
    });

    toggle.addEventListener("click", function () {
      if (open) close();
      else {
        open = true;
        cur = 0;
        render();
      }
      input.focus();
    });

    function empty() {
      chosen = { label: "", tag: "" };
      input.value = "";
      hidden.value = "";
      query = "";
      phase = "idle";
      results = [];
      settled();
      close();
      ends();
      full();
    }

    clear.addEventListener("click", function () {
      empty();
      declined = true;
      say("Type effacé");
      input.focus();
    });

    root.addEventListener("type-reset", function () {
      empty();
      proposed = null;
      declined = false;
    });

    // La proposition d'après le nom (#1138).
    var proposeUrl = root.getAttribute("data-propose");
    var form = root.closest("form");
    var nameField =
      proposeUrl && form && form.querySelector('[name="' + root.getAttribute("data-propose-from") + '"]');
    var proposing = 0;

    // Le champ attend une proposition : vide, ou tenant encore la dernière.
    function free() {
      if (declined || open || input.value !== chosen.label) return false;
      return !chosen.tag || (!!proposed && proposed.tag === chosen.tag && proposed.label === chosen.label);
    }

    function note(text) {
      var span = root.querySelector("[data-type-note]");
      if (!span) {
        span = document.createElement("span");
        span.className = "muted";
        span.id = input.id.replace("item-type", "item-type-note");
        span.setAttribute("data-type-note", "");
        root.querySelector('[id^="item-type-hint"]').before(span);
        input.setAttribute("aria-describedby", input.getAttribute("aria-describedby") + " " + span.id);
      }
      span.textContent = text;
      span.hidden = false;
    }

    function propose() {
      var name = nameField.value.trim();
      var mine = ++proposing;
      if (!name || !free()) return;
      var body =
        "name=" + encodeURIComponent(name.slice(0, MAX_NAME)) +
        "&group=" + encodeURIComponent(root.getAttribute("data-propose-group"));
      fetch(proposeUrl, {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/x-www-form-urlencoded" },
        body: body
      })
        .then(function (answer) {
          if (!answer.ok) throw new Error(answer.status);
          return answer.json();
        })
        .then(function (t) {
          if (mine !== proposing || !t || !t.tag || !free()) return;
          chosen = { label: t.label, tag: t.tag };
          proposed = chosen;
          input.value = t.label;
          hidden.value = t.tag;
          settled();
          ends();
          full();
          if (t.note) note(t.note);
          say("Type proposé : " + t.label + (t.note ? ". " + t.note : ""));
        })
        .catch(function () {
          // Sans proposition, le champ reste tel quel.
        });
    }

    if (nameField) nameField.addEventListener("change", propose);

    // Quitter le champ : le type dont le nom a été tapé en entier est
    // choisi, sinon le champ revient au type choisi avant.
    root.addEventListener("focusout", function () {
      setTimeout(function () {
        if (root.contains(document.activeElement)) return;
        if (input.value !== chosen.label || hidden.value !== chosen.tag) {
          var typed = fold(input.value.trim());
          var same = -1;
          options().forEach(function (o, i) {
            if (same < 0 && typed && fold(o.label) === typed) same = i;
          });
          if (same >= 0) {
            choose(same);
            return;
          }
          // Le champ effacé à la main vaut ✕.
          if (!typed) chosen = { label: "", tag: "" };
          restore();
        }
        if (open) close();
      }, 0);
    });

    ends();
  }
})();
