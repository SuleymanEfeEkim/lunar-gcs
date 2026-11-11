import { beforeEach, describe, expect, it } from 'vitest'
import { fireEvent, render, screen } from '@testing-library/react'
import i18n from '@/i18n'
import tr from '@/i18n/locales/tr.json'
import type { WidgetInstance } from '@/store/layout'
import { CameraWidget } from './CameraWidget'

describe('CameraWidget', () => {
  const dummyWidget: WidgetInstance = {
    id: 'cam-1',
    type: 'camera',
    anchorX: 'left',
    anchorY: 'top',
    offsetX: 100,
    offsetY: 100,
    w: 480,
    h: 270,
  }

  beforeEach(async () => {
    await i18n.changeLanguage('tr')
  })

  it('renders empty state with URL input, connect button, and quick-picks', () => {
    render(<CameraWidget widget={dummyWidget} />)

    expect(screen.getByText(tr.camera.title)).toBeInTheDocument()
    expect(screen.getByPlaceholderText(tr.camera.urlPlaceholder)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: tr.camera.connect })).toBeInTheDocument()
    expect(screen.getByText('UDP RTP :5600')).toBeInTheDocument()
    expect(screen.getByText('SIYI RTSP')).toBeInTheDocument()
    expect(screen.getByText('HTTP MJPEG')).toBeInTheDocument()
  })

  it('clicking a quick-pick populates the input and connects', async () => {
    render(<CameraWidget widget={dummyWidget} />)

    const udpPick = screen.getByText('UDP RTP :5600')
    fireEvent.click(udpPick)

    // Switches to playing view with canvas
    expect(await screen.findByRole('button', { name: tr.camera.disconnect })).toBeInTheDocument()
    expect(screen.getByText(/UDP 0.0.0.0:5600/)).toBeInTheDocument()
  })

  it('manual URL input and connect button transitions to playing state', async () => {
    render(<CameraWidget widget={dummyWidget} />)

    const input = screen.getByPlaceholderText(tr.camera.urlPlaceholder)
    fireEvent.change(input, { target: { value: 'rtsp://192.168.144.25:8554/main.264' } })

    const connectBtn = screen.getByRole('button', { name: tr.camera.connect })
    fireEvent.click(connectBtn)

    expect(await screen.findByRole('button', { name: tr.camera.disconnect })).toBeInTheDocument()
    expect(screen.getByText(/RTSP 192.168.144.25:8554/)).toBeInTheDocument()
  })

  it('connecting to HTTP MJPEG stream renders an img tag', async () => {
    render(<CameraWidget widget={dummyWidget} />)

    const mjpegPick = screen.getByText('HTTP MJPEG')
    fireEvent.click(mjpegPick)

    expect(await screen.findByRole('button', { name: tr.camera.disconnect })).toBeInTheDocument()
    const img = screen.getByRole('img', { name: tr.camera.title })
    expect(img).toBeInTheDocument()
    expect(img).toHaveAttribute('src', 'http://192.168.144.25:8080/stream.mjpg')
  })

  it('clicking stop button returns to empty state', async () => {
    render(<CameraWidget widget={dummyWidget} />)

    const udpPick = screen.getByText('UDP RTP :5600')
    fireEvent.click(udpPick)

    const stopBtn = await screen.findByRole('button', { name: tr.camera.disconnect })
    fireEvent.click(stopBtn)

    expect(await screen.findByRole('button', { name: tr.camera.connect })).toBeInTheDocument()
  })
})
