/*
 * Runs inside a slide's sandboxed frame, after the slide's markup. It draws the
 * slide format's own elements (icons and connectors), and reveals fragments
 * when the host steps through them. The host learns how many steps the slide
 * has from one message and sends the step to show.
 */
(function (host) {
  var SVG = 'http://www.w3.org/2000/svg';

  // Stroke icons on a 24px grid, drawn with the element's text colour.
  var ICONS = {
    Activity: 'M3 12h4l3-8 4 16 3-8h4',
    Book: 'M4 5a2 2 0 0 1 2-2h14v16H6a2 2 0 0 0-2 2zM4 21a2 2 0 0 0 2 2h14M9 7h7',
    Chart: 'M4 20V4M4 20h16M8 16v-4M12 16V8M16 16v-6',
    Chat: 'M4 5h16v11H9l-5 4z',
    Check: 'M5 12.5l4.5 4.5L19 7.5',
    CheckCircle: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM8 12.5l3 3 5-6',
    Clock: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3.5 2',
    Cloud: 'M7 18a4 4 0 0 1-.6-7.96A6 6 0 0 1 18 9.5 4.3 4.3 0 0 1 17.5 18z',
    Code: 'M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16',
    Database:
      'M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zM4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3',
    Globe:
      'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c2.5 2.5 3.8 5.5 3.8 9s-1.3 6.5-3.8 9c-2.5-2.5-3.8-5.5-3.8-9S9.500 5.500 12 3z',
    GraduationCap:
      'M2 9l10-5 10 5-10 5zM6 11.5V16c0 1.400 2.700 3 6 3s6-1.600 6-3v-4.500M22 9v6',
    Home: 'M3 11l9-8 9 8M5 9.500V20h5v-6h4v6h5V9.500',
    Key: 'M15 3a6 6 0 1 0 0 12 6 6 0 0 0 0-12zM10.500 13.500L3 21M6 18l3 3M16.500 7.500h.010',
    Lightbulb:
      'M9 18h6M10 21h4M12 3a6 6 0 0 0-3.500 10.900c.600.500 1 1.200 1 2.100h5c0-.900.400-1.600 1-2.100A6 6 0 0 0 12 3z',
    Lightning: 'M13 2L4 14h7l-1 8 9-12h-7z',
    Link: 'M10 14a4 4 0 0 0 5.700 0l3-3a4 4 0 0 0-5.700-5.700l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3a4 4 0 0 0 5.700 5.700l1-1',
    Lock: 'M6 11h12v10H6zM8.500 11V7.500a3.500 3.500 0 0 1 7 0V11',
    PaperPlane: 'M21 3L3 10.500l7 3 3 7zM10 13.500L21 3',
    Play: 'M7 4l13 8-13 8z',
    Search:
      'M10.500 3a7.500 7.500 0 1 0 0 15 7.500 7.500 0 0 0 0-15zM16 16l5 5',
    Settings:
      'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 2v3M12 19v3M4.900 4.900l2.100 2.100M17 17l2.100 2.100M2 12h3M19 12h3M4.900 19.100L7 17M17 7l2.100-2.100',
    Star: 'M12 3l2.700 5.800 6.300.800-4.600 4.400 1.200 6.300L12 17.200 6.400 20.300l1.200-6.300L3 9.600l6.300-.800z',
    ThumbsUp:
      'M7 11v9H4v-9zM7 11l4-8a2.500 2.500 0 0 1 2.500 2.500V9h5a2 2 0 0 1 2 2.300l-1.200 7A2 2 0 0 1 17.300 20H7',
    Tool: 'M14 6a4 4 0 0 0 5.300 5.300L21 13l-8 8-1.700-1.700 5.300-5.300A4 4 0 0 1 11 9L5.700 14.300 4 12.600 12 4.600z',
    Trust:
      'M12 3l8 3v6c0 4.500-3.300 7.800-8 9-4.700-1.200-8-4.500-8-9V6zM8.500 12l2.500 2.500 4.500-5',
    Users:
      'M9 4a3.500 3.500 0 1 0 0 7 3.500 3.500 0 0 0 0-7zM2.500 20a6.500 6.500 0 0 1 13 0M16 4.500a3.500 3.500 0 0 1 0 6.500M18 14.500a6.500 6.500 0 0 1 3.500 5.500',
    Verified:
      'M12 2l2.400 2.100 3.200-.300.900 3.100 2.700 1.700-1.200 3 1.200 3-2.700 1.700-.900 3.100-3.200-.300L12 21.200l-2.400-2.100-3.200.300-.900-3.100L2.800 14.600l1.200-3-1.200-3 2.700-1.700.900-3.100 3.200.300zM8.500 12l2.500 2.500 4.500-5',
    Warning: 'M12 3l10 18H2zM12 10v5M12 18h.010',
    Wrench:
      'M15 4a5 5 0 0 0-4.700 6.700L3 18l3 3 7.300-7.300A5 5 0 0 0 20 9l-3 3-3-3 3-3a5 5 0 0 0-2-2z',
  };

  function drawIcons() {
    document.querySelectorAll('x-icon').forEach(function (icon) {
      var path = ICONS[icon.getAttribute('name')];
      if (!path || icon.firstChild) return;

      var svg = document.createElementNS(SVG, 'svg');
      svg.setAttribute('viewBox', '0 0 24 24');
      svg.setAttribute('fill', 'none');
      svg.setAttribute('stroke', 'currentColor');
      svg.setAttribute('stroke-width', '1.75');
      svg.setAttribute('stroke-linecap', 'round');
      svg.setAttribute('stroke-linejoin', 'round');
      svg.setAttribute('aria-hidden', 'true');
      var shape = document.createElementNS(SVG, 'path');
      shape.setAttribute('d', path);
      svg.appendChild(shape);
      icon.appendChild(svg);
    });
  }

  /** A coordinate attribute in px, where `%` is of the box the connector sits in. */
  function length(value, full) {
    if (value === null || value === '') return undefined;
    var number = parseFloat(value);
    if (!Number.isFinite(number)) return undefined;
    return /%\s*$/.test(value) ? (number / 100) * full : number;
  }

  /** The corners a connector's line passes through, for each route. */
  function routePoints(route, x1, y1, x2, y2) {
    if (route === 'hv')
      return [
        [x1, y1],
        [x2, y1],
        [x2, y2],
      ];
    if (route === 'vh')
      return [
        [x1, y1],
        [x1, y2],
        [x2, y2],
      ];
    var middle = (x1 + x2) / 2;
    if (route === 'elbow') {
      return [
        [x1, y1],
        [middle, y1],
        [middle, y2],
        [x2, y2],
      ];
    }
    return [
      [x1, y1],
      [x2, y2],
    ];
  }

  /** An arrowhead at `tip`, pointing away from `from`. Its size does not follow the line's length. */
  function arrowHead(svg, from, tip, width, kind, color) {
    var angle = Math.atan2(tip[1] - from[1], tip[0] - from[0]);
    var size = Math.max(12, width * 5);
    var spread = Math.PI / 7;
    var left = [
      tip[0] - size * Math.cos(angle - spread),
      tip[1] - size * Math.sin(angle - spread),
    ];
    var right = [
      tip[0] - size * Math.cos(angle + spread),
      tip[1] - size * Math.sin(angle + spread),
    ];
    var head = document.createElementNS(SVG, 'path');
    var closed = kind === 'filled';
    head.setAttribute(
      'd',
      'M' +
        left.join(' ') +
        'L' +
        tip.join(' ') +
        'L' +
        right.join(' ') +
        (closed ? 'Z' : '')
    );
    head.setAttribute('fill', closed ? color : 'none');
    head.setAttribute('stroke', color);
    head.setAttribute('stroke-width', String(width));
    head.setAttribute('stroke-linecap', 'round');
    head.setAttribute('stroke-linejoin', 'round');
    svg.appendChild(head);
  }

  /**
   * The line's weight, read once from the element's border and kept, since
   * the border is then hidden. Its dash is kept beside it.
   */
  function lineWidth(connector, style) {
    var width = parseFloat(connector.dataset.lineWidth || '');
    if (Number.isFinite(width)) return width;

    // Read before the border is made solid: computed style is live.
    connector.dataset.lineDash = style.borderTopStyle;
    // A border with no style has no width, so it is measured as solid.
    connector.style.borderStyle = 'solid';
    var specified = parseFloat(getComputedStyle(connector).borderTopWidth);
    // `medium` (3px) means no width was set: the format's default is 2px.
    width = connector.style.borderWidth || specified !== 3 ? specified : 2;
    connector.dataset.lineWidth = String(width);
    connector.style.setProperty('border', 'none', 'important');
    return width;
  }

  /** Where the line starts and ends, in the slide's own pixels. */
  function connectorEnds(connector) {
    var box = connector.parentElement.getBoundingClientRect();
    var scale =
      box.width / (connector.parentElement.offsetWidth || box.width || 1);
    var ends = [
      length(connector.getAttribute('x1'), box.width / scale),
      length(connector.getAttribute('y1'), box.height / scale),
      length(connector.getAttribute('x2'), box.width / scale),
      length(connector.getAttribute('y2'), box.height / scale),
    ];
    var placed = ends.every(function (value) {
      return value !== undefined;
    });
    if (placed) {
      connector.style.position = 'absolute';
      connector.style.left = '0';
      connector.style.top = '0';
      connector.style.width = '0';
      connector.style.height = '0';
      return ends;
    }

    // A flow connector runs corner to corner of its own box.
    var own = connector.getBoundingClientRect();
    var w = own.width / scale;
    var h = own.height / scale;
    var from = connector.getAttribute('from') || 'tl';
    var x1 = from.charAt(1) === 'r' ? w : 0;
    var y1 = from.charAt(0) === 'b' ? h : 0;
    var x2 = w - x1;
    var y2 = h - y1;
    if (h < 1) y1 = y2 = h / 2;
    if (w < 1) x1 = x2 = w / 2;
    return [x1, y1, x2, y2];
  }

  function drawConnector(connector) {
    var existing = connector.querySelector(':scope > svg');
    if (existing) existing.remove();

    // The line takes its colour, weight and dash from the element's own CSS.
    var style = getComputedStyle(connector);
    var color = style.color;
    var width = lineWidth(connector, style);
    var ends = connectorEnds(connector);
    var x1 = ends[0];
    var y1 = ends[1];
    var x2 = ends[2];
    var y2 = ends[3];

    var points = routePoints(connector.getAttribute('route'), x1, y1, x2, y2);
    var svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('width', '1');
    svg.setAttribute('height', '1');
    svg.setAttribute('aria-hidden', 'true');
    var line = document.createElementNS(SVG, 'path');
    line.setAttribute(
      'd',
      'M' +
        points
          .map(function (point) {
            return point.join(' ');
          })
          .join('L')
    );
    line.setAttribute('fill', 'none');
    line.setAttribute('stroke', color);
    line.setAttribute('stroke-width', String(width));
    line.setAttribute('stroke-linejoin', 'round');
    var lineDash = connector.dataset.lineDash;
    if (lineDash === 'dashed')
      line.setAttribute('stroke-dasharray', width * 4 + ' ' + width * 3);
    if (lineDash === 'dotted') {
      line.setAttribute('stroke-dasharray', '0 ' + width * 2.5);
      line.setAttribute('stroke-linecap', 'round');
    }
    svg.appendChild(line);

    var head = connector.getAttribute('head') || 'end';
    var headEnd =
      connector.getAttribute('head-end') ||
      (head === 'none' ? 'none' : 'filled');
    var headStart =
      connector.getAttribute('head-start') ||
      (head === 'both' ? 'filled' : 'none');
    var last = points.length - 1;
    if (headEnd !== 'none')
      arrowHead(svg, points[last - 1], points[last], width, headEnd, color);
    if (headStart !== 'none')
      arrowHead(svg, points[1], points[0], width, headStart, color);
    connector.appendChild(svg);
  }

  function drawConnectors() {
    document.querySelectorAll('x-connector').forEach(drawConnector);
  }

  /**
   * Fragments in the order they are revealed: those with an index first, lowest
   * first, then the rest in document order. Fragments sharing an index share a step.
   */
  function fragmentSteps() {
    var indexed = {};
    var plain = [];
    document.querySelectorAll('.fragment').forEach(function (element) {
      var index = parseInt(
        element.getAttribute('data-fragment-index') || '',
        10
      );
      if (!Number.isFinite(index)) {
        plain.push([element]);
        return;
      }
      if (!indexed[index]) indexed[index] = [];
      indexed[index].push(element);
    });

    var ordered = Object.keys(indexed)
      .map(Number)
      .sort(function (a, b) {
        return a - b;
      })
      .map(function (index) {
        return indexed[index];
      });
    return ordered.concat(plain);
  }

  var steps = fragmentSteps();

  /** Reveal the first `count` steps; the newest revealed step is the current one. */
  function showSteps(count) {
    steps.forEach(function (elements, index) {
      elements.forEach(function (element) {
        element.classList.toggle('visible', index < count);
        element.classList.toggle('current-fragment', index === count - 1);
      });
    });
  }

  var still = document.documentElement.hasAttribute('data-still');
  showSteps(still ? steps.length : 0);
  drawIcons();
  drawConnectors();
  // Web fonts change text sizes, and with them the boxes that connectors join.
  if (document.fonts)
    document.fonts.addEventListener('loadingdone', drawConnectors);

  addEventListener('message', function (event) {
    if (event.source !== host || !event.data) return;
    var step = event.data.macroSlideStep;
    if (typeof step === 'number') showSteps(step);
  });
  host.postMessage({ macroSlideFragments: steps.length }, '*');
})(parent);
