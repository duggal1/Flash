export function waveform(canvas) {
  const ctx = canvas.getContext('2d')
  let width, height, ink
  function draw(levels, progress = 0) {
    if (!ink) return
    ctx.clearRect(0, 0, width, height)
    const center = height / 2
    ctx.beginPath()
    ctx.moveTo(0, center)
    let smooth = 0
    for (let x = 1; x <= width; x++) {
      const t = x / width
      const sample = levels
        ? (levels[Math.floor(t * (levels.length - 1))] - 128) / 48
        : Math.sin(t * 33) * Math.cos(t * 7)
      smooth += (sample - smooth) * (levels ? 0.32 : 1)
      const gain = Math.sin(t * Math.PI) ** 2
      ctx.lineTo(x, center + Math.max(-1, Math.min(1, smooth)) * gain * (center - 2))
    }
    ctx.strokeStyle = ink
    ctx.lineWidth = 2.5
    ctx.lineJoin = 'round'
    ctx.stroke()
    if (progress > 0 && progress < 1) {
      ctx.save()
      const rest = new Path2D()
      rest.rect(progress * width, 0, width, height)
      ctx.clip(rest)
      ctx.strokeStyle = '#ffdbebcc'
      ctx.stroke()
      ctx.restore()
    }
  }
  new ResizeObserver(() => {
    const scale = Math.min(devicePixelRatio, 2)
    width = canvas.clientWidth
    height = canvas.clientHeight
    canvas.width = Math.round(width * scale)
    canvas.height = Math.round(height * scale)
    ctx.setTransform(scale, 0, 0, scale, 0, 0)
    ink = ctx.createLinearGradient(0, 0, width, 0)
    ink.addColorStop(0, '#ffbcb5')
    ink.addColorStop(0.45, '#ff277c')
    ink.addColorStop(0.75, '#dc319b')
    ink.addColorStop(1, '#ffb3da')
    draw()
  }).observe(canvas)
  return draw
}
