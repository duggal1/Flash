import { groupPrice } from './price.js'

const size = document.querySelector('input')
const output = document.querySelector('output')
function refresh() {
  output.value = '$' + groupPrice(size.valueAsNumber)
}
document.querySelector('button').onclick = () => {
  size.stepUp()
  refresh()
}
size.addEventListener('input', refresh)
refresh()
