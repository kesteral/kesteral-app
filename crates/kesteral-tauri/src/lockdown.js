document.addEventListener('contextmenu', function (e) {
  var t = e.target;
  var editable = t && (t.closest('input, textarea, [contenteditable]') || (window.getSelection() + '').length);
  if (!editable) e.preventDefault();
});
document.addEventListener('keydown', function (e) {
  var k = (e.key || '').toLowerCase();
  var mod = e.ctrlKey || e.metaKey;
  if (k === 'f5' || (mod && (k === 'r' || k === 'p' || k === 'u' || k === 'j')) || (mod && e.shiftKey && k === 'i')) {
    e.preventDefault();
  }
}, true);
